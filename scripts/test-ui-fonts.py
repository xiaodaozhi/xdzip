#!/usr/bin/env python3
"""Exercise automatic glyph updates, offline integrity, concurrency and consumers."""
import copy
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from urllib.error import HTTPError
import xml.etree.ElementTree as ET

from fontTools.ttLib import TTFont
import ui_fonts as fonts

ROOT = fonts.ROOT


class FontTests(unittest.TestCase):
    def setUp(self):
        parent = ROOT / 'build/test-ui-fonts'
        parent.mkdir(parents=True, exist_ok=True)
        self.temporary = tempfile.TemporaryDirectory(dir=parent)
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        spec = copy.deepcopy(fonts.configuration())
        spec['inputs'] = ['resources/i18n/*.json', 'apps/desktop/ui/**/*.qml',
                          'apps/desktop/**/*.cpp', 'apps/desktop/**/*.h']
        for name, data in [(fonts.SPEC, json.dumps(spec).encode()),
                           (Path(spec['license']['path']), (ROOT / spec['license']['path']).read_bytes()),
                           (Path(spec['editor_font']['license']['path']),
                            (ROOT / spec['editor_font']['license']['path']).read_bytes())]:
            target = self.root / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
        self.output = self.root / 'build/generated/fonts'
        self.cache = self.root / 'build/toolchain/fonts'
        self.label('current.json', '确定')

    def label(self, name, text):
        target = self.root / 'resources/i18n' / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps({'messages': {'example': text}}, ensure_ascii=False), encoding='utf-8')
        return target

    def prepare(self):
        recipe = fonts.configuration(self.root)['editor_font']
        path = Path(recipe['sha256']) / 'source.ttf'
        fonts.atomic_write(self.cache / path, (fonts.DEFAULT_CACHE / path).read_bytes())
        return fonts.prepare(self.cache, source=fonts.source_path(), root=self.root)

    def build(self, **options):
        return fonts.generate(self.output, cache=self.cache, root=self.root, **options)

    def test_new_text_and_added_deleted_files_update_coverage_without_manual_subset(self):
        self.prepare()
        initial = self.build()
        path = self.output / initial['native']['path']
        before = path.stat().st_mtime_ns
        self.label('current.json', '确定确定')
        self.assertEqual(self.build(), initial)
        self.assertEqual(path.stat().st_mtime_ns, before)
        extra = self.label('new-language.json', '龘')
        expanded = self.build()
        self.assertNotEqual(expanded['input_key'], initial['input_key'])
        self.assertIn(ord('龘'), TTFont(path).getBestCmap())
        extra.unlink()
        self.assertEqual(self.build(), initial)

    def test_recursive_qml_cpp_and_unicode_escapes_are_collected(self):
        qml = self.root / 'apps/desktop/ui/nested/Label.qml'
        qml.parent.mkdir(parents=True)
        qml.write_text('Text { text: qsTr("\\u9F98") }', encoding='utf-8')
        cpp = self.root / 'apps/desktop/nested/Label.cpp'
        cpp.parent.mkdir(parents=True)
        cpp.write_text('tr("麤"); QStringLiteral("靐");', encoding='utf-8')
        self.assertTrue(set(map(ord, '龘麤靐')) <= fonts.current_characters(self.root))
        self.assertEqual(fonts.decoded_characters(r'\ud840\udc00'), {0x20000})

    def test_native_only_shell_catalog_does_not_supply_qt_glyphs(self):
        header = self.root / 'apps/desktop/shell/NativeMessages.h'
        header.parent.mkdir(parents=True)
        header.write_text('const char *label = "압축 파일";', encoding='utf-8')
        self.assertNotIn(ord('압'), fonts.current_characters(self.root))

    def test_fresh_generations_are_identical_and_ttf_is_same_source(self):
        self.prepare()
        first = self.build()
        other = self.root / 'build/second-fonts'
        second = fonts.generate(other, cache=self.cache, root=self.root)
        self.assertEqual(first, second)
        for kind in ('subset', 'native', 'editor'):
            self.assertEqual((self.output / first[kind]['path']).read_bytes(),
                             (other / second[kind]['path']).read_bytes())
        font = TTFont(self.output / first['subset']['path'], recalcTimestamp=False)
        font.flavor = None
        data = io.BytesIO()
        font.save(data)
        self.assertEqual(data.getvalue(), (self.output / first['native']['path']).read_bytes())
        with TTFont(self.output / first['editor']['path']) as editor:
            self.assertEqual(sorted(editor.getBestCmap()), list(range(0x20, 0x7F)))
            self.assertEqual(editor['name'].getDebugName(1), 'Xdzip Editor Mono')
            self.assertNotIn('GSUB', editor)
            advances = {editor['hmtx'][glyph][0] for glyph in editor.getBestCmap().values()}
            self.assertEqual(len(advances), 1)

    def test_corrupt_generated_bytes_fail_check_and_are_repaired_by_build(self):
        self.prepare()
        initial = self.build()
        (self.output / initial['native']['path']).write_bytes(b'corrupt')
        with self.assertRaises(ValueError):
            self.build(check=True)
        self.assertEqual(self.build(), initial)

    def test_offline_cache_missing_corrupt_and_wrong_import_fail(self):
        with self.assertRaisesRegex(ValueError, 'missing'):
            fonts.prepare(self.cache, offline=True, root=self.root)
        wrong = self.root / 'wrong.ttf'
        wrong.write_bytes(b'not the pinned upstream font')
        with self.assertRaisesRegex(ValueError, 'SHA-256'):
            fonts.prepare(self.cache, source=wrong, root=self.root)
        source = self.prepare()
        self.build()
        source.write_bytes(b'corrupt')
        with self.assertRaisesRegex(ValueError, 'SHA-256'):
            self.build()

    def test_prepare_retries_a_transient_http_failure_before_publishing(self):
        contents = b'pinned upstream font'
        pin = hashlib.sha256(contents).hexdigest()
        recipe_path = self.root / fonts.SPEC
        spec = fonts.configuration(self.root)
        spec['upstream']['sha256'] = pin
        recipe_path.write_text(json.dumps(spec), encoding='utf-8')
        url = spec['upstream']['url']
        with patch.object(fonts.urllib.request, 'urlopen', side_effect=[
                HTTPError(url, 502, 'gateway error', None, None), io.BytesIO(contents)]) as request, \
                patch.object(fonts.time, 'sleep') as delay:
            self.assertEqual(fonts.prepare(self.cache, root=self.root).read_bytes(), contents)
        self.assertEqual(request.call_count, 2)
        delay.assert_called_once_with(2)

    def test_source_download_rejects_permanent_http_and_invalid_bytes_without_retry(self):
        url = 'https://invalid.test/font.ttf'
        for response, message in [(HTTPError(url, 404, 'missing', None, None), 'HTTP 404'),
                                  (io.BytesIO(b'wrong'), 'pinned SHA-256')]:
            with self.subTest(message=message), patch.object(fonts.urllib.request, 'urlopen',
                                                            side_effect=[response]) as request:
                with self.assertRaisesRegex(ValueError, message):
                    fonts.fetch_source(url, 'editor', '0' * 64, timeout=40)
                request.assert_called_once_with(url, timeout=40)

    def test_stale_manifest_is_rejected_by_consumers_without_regeneration(self):
        self.prepare()
        self.build()
        self.label('current.json', '新增字')
        with self.assertRaisesRegex(ValueError, 'stale'):
            fonts.load_manifest(self.output, root=self.root)

    def test_parallel_processes_publish_one_complete_generation(self):
        self.prepare()
        code = ('import sys;sys.path.insert(0,sys.argv[1]);import ui_fonts as f;'
                'from pathlib import Path;f.generate(Path(sys.argv[2]),cache=Path(sys.argv[3]),root=Path(sys.argv[4]))')
        command = [sys.executable, '-c', code, str(ROOT / 'scripts'), str(self.output), str(self.cache), str(self.root)]
        processes = [subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE) for _ in range(2)]
        try:
            for process in processes:
                stdout, stderr = process.communicate(timeout=90)
                self.assertEqual(process.returncode, 0, (stdout + stderr).decode(errors='replace'))
        finally:
            for process in processes:
                if process.poll() is None:
                    process.kill()
                    process.wait()
        fonts.load_manifest(self.output, root=self.root)

    def test_source_output_locations_are_rejected(self):
        with self.assertRaisesRegex(ValueError, 'build/'):
            fonts.generate(self.root / 'design/assets/fonts', root=self.root)

    def test_resource_audit_binds_font_bytes(self):
        fonts.generate()
        spec = importlib.util.spec_from_file_location('font_resources', ROOT / 'scripts/check-runtime-resources.py')
        resources = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(resources)
        qrc = ROOT / 'apps/desktop/ui.qrc'
        files = []
        for group in ET.parse(qrc).getroot().findall('qresource'):
            for file in group.findall('file'):
                files.append({'resource': ':' + group.get('prefix', '') + '/' + file.get('alias', file.text),
                              'sha256': fonts.digest(qrc.parent / file.text)})
        for catalog in (ROOT / 'resources/i18n').glob('*.json'):
            files.append({'resource': ':/xdzip/i18n/' + catalog.name, 'sha256': fonts.digest(catalog)})
        manifest = fonts.load_manifest(fonts.DEFAULT_OUTPUT)
        for font in fonts.native_fonts(manifest):
            files.append({'resource': ':/xdzip/fonts/' + font['path'], 'sha256': font['sha256']})
        report = {'runs': [{'events': [{'event': 'resource_manifest', 'files': files}]}]}
        self.assertEqual(len(resources.check(report, fonts.DEFAULT_OUTPUT)), len(files))
        files[-1]['sha256'] = '0' * 64
        with self.assertRaisesRegex(ValueError, 'bytes'):
            resources.check(report, fonts.DEFAULT_OUTPUT)



if __name__ == '__main__':
    unittest.main()
