"""Use aqtinstall==3.3.0 and the optional R2 test dependencies, offline."""
from dataclasses import replace
import hashlib
import importlib.metadata
import io
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import py7zr
import ci_r2
import desktop
import qt_sdk as sdk


class CacheTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.host = 'linux'
        self.records = {}
        self.data = {}
        version = '6.8.2-0-202501260838'
        for package, module in zip(sdk.packages(self.host), ['qtbase', 'qtimageformats']):
            buffer = io.BytesIO()
            with py7zr.SevenZipFile(buffer, 'w') as archive:
                archive.writestr(b'valid', '6.8.2/gcc_64/' + module)
                if module == 'qtbase':
                    archive.writestr(b'QT_EDITION = OpenSource', '6.8.2/gcc_64/mkspecs/qconfig.pri')
                    archive.writestr(b'', '6.8.2/gcc_64/bin/fixture')
            raw = buffer.getvalue()
            url = sdk.ORIGIN + sdk.repository(self.host) + package + '/' + version + module + '-Linux.7z'
            self.data[url] = raw
            item = dict(url=url, bytes=len(raw), sha256=hashlib.sha256(raw).hexdigest())
            self.records[package] = dict(version=version, archives=[item])
        hosts = patch.dict(sdk.HOSTS, linux=(*sdk.HOSTS['linux'][:2], sum(map(len, self.data.values()))))
        hosts.start()
        self.addCleanup(hosts.stop)
        self.xml, self.pins = sdk.resolve(self.host, self.records, self.root)
        for pin in self.pins:
            pin.path.parent.mkdir(parents=True, exist_ok=True)
            pin.path.write_bytes(self.data[pin.url])
        self.job = object.__new__(desktop.Workflow)
        self.job.platform_spec = desktop.PLATFORMS['Linux']
        self.job.env = dict(os.environ, HOME=str(self.root), XDZIP_PINNED_QT='linux')
        self.job.python = sys.executable

    def test_reviewed_scopes(self):
        with patch.dict(sdk.HOSTS, linux=('linux_x64', 'linux_gcc_64', 204360127)):
            groups = {h: list(ci_r2.pins('sdk-' + h)) for h in sdk.HOSTS}
        self.assertEqual({h: len(items) for h, items in groups.items()}, {'linux': 8, 'windows': 8, 'mac': 6})
        self.assertEqual(sum(p.limit for items in groups.values() for p in items), 1211222730)
        self.assertIn('8cacc4e1b7567f12183df46bf1e7b3d7a7ce467e1266db3d93799d0e75acfd87',
                      [p.sha256 for p in groups['windows']])
        for p in groups['mac']:
            self.assertIn('X86_64-ARM64', p.url)
            self.assertEqual(p.blob, replace(p, path=self.root / 'arm64' / p.path.name).blob)

    def test_aqt_selects_every_reviewed_archive(self):
        with patch.dict(os.environ, HOME=str(self.root)):
            from aqt.archives import QtArchives
        with patch.dict(sdk.HOSTS, linux=('linux_x64', 'linux_gcc_64', 204360127)):
            for host, (_, arch, _) in sdk.HOSTS.items():
                xml, pins = sdk.locked(host)

                def lookup(path, silent=False):
                    if silent:
                        return None
                    self.assertEqual('/' + path, sdk.repository(host) + 'Updates.xml')
                    return xml.decode()

                with patch.object(QtArchives, '_download_update_xml', side_effect=lookup):
                    result = QtArchives(host, 'desktop', '6.8.2', arch, sdk.ORIGIN, modules=['qtimageformats'])
                self.assertCountEqual([sdk.ORIGIN + '/' + p.archive_path for p in result.get_packages()],
                                      [p.url for p in pins])

    def test_metadata(self):
        def fetch(url):
            if url.endswith('/Updates.xml'):
                return self.xml.decode()
            item = next(p for p in self.pins if p.url + '.mirrorlist' == url)
            return ('<li>Path: ' + item.url.removeprefix(sdk.ORIGIN) +
                    f' </li><li>Size: ({item.limit} bytes) </li><li>SHA-256 Hash: <code>{item.sha256}</code></li>')
        with patch.object(sdk, 'metadata', side_effect=fetch):
            self.assertEqual(sdk.review('linux'), self.records)
        with patch.object(sdk, 'metadata', side_effect=lambda u: fetch(u).replace('SHA-256', 'SHA-1')):
            with self.assertRaises(ValueError):
                sdk.review('linux')

    def test_mirror_to_aqt(self):
        env = self.root / 'env'
        objects = {}
        for pin in self.pins:
            objects[pin.blob] = pin.path.read_bytes()
            objects[pin.manifest] = ci_r2.encode(dict(pin.identity, bytes=pin.limit))
            pin.path.unlink()

        class Memory:
            def get_object(self, *, Bucket, Key):
                if Key not in objects:
                    raise ci_r2.Missing
                data = objects[Key]
                return dict(Body=io.BytesIO(data), ContentLength=len(data))

        reader = ci_r2.Mirror(Memory(), False, 30)

        def measure(label, target):
            started = time.monotonic()
            self.job.install_qt(self.root, target)
            for module in ['qtbase', 'qtimageformats']:
                self.assertEqual((target/'6.8.2/gcc_64'/module).read_bytes(), b'valid')
            print(label, 'synthetic archive bytes', sum(map(len, self.data.values())),
                  'install seconds', round(time.monotonic() - started, 3))
        first = self.pins[0]
        manifest = objects.pop(first.manifest)
        with patch.dict(os.environ, GITHUB_ENV=str(env)), patch.object(ci_r2, 'connect', return_value=reader), \
                patch.object(ci_r2.platform, 'system', return_value='Linux'), \
                patch.object(ci_r2, 'pins', side_effect=lambda s: self.pins if s == 'sdk-linux' else []):
            def read():
                ci_r2.main(['--scope', 'native', '--mode', 'read', '--with-qt'])
            read()
            self.assertFalse(env.exists())
            # Substitute a second, independent loopback origin for stock aqt.
            # No per-user settings, public traffic or credentials.
            upstream = []
            for pin in self.pins:
                origin = replace(pin, path=self.root/'upstream'/pin.path.name)
                origin.path.parent.mkdir(exist_ok=True)
                origin.path.write_bytes(self.data[pin.url])
                upstream.append(origin)

            def fallback(command, cwd):
                config = command[command.index('--config') + 1]
                with patch.dict(self.job.env, AQT_CONFIG=config, XDZIP_PINNED_QT='',
                                no_proxy='127.0.0.1', NO_PROXY='127.0.0.1'):
                    measure('missing manifest, independent upstream', self.root/'cold')

            with patch.object(sdk, 'locked', return_value=(self.xml, upstream)):
                sdk.install(fallback, sys.executable, ['linux', 'desktop', '6.8.2', 'linux_gcc_64'], self.root)
            objects[first.manifest] = ci_r2.encode(dict(first.identity, bytes=first.limit - 1))
            with self.assertRaises(ValueError):
                read()
            objects[first.manifest] = manifest
            objects[first.blob] = b'x' * first.limit
            with self.assertRaises(ValueError):
                read()
            self.assertFalse(first.path.exists())
            self.assertFalse(env.exists())
            objects[first.blob] = self.data[first.url]
            self.pins[1].path.unlink()
            read()
        self.assertEqual(env.read_text().strip(), 'XDZIP_PINNED_QT=linux')
        with patch.object(sdk, 'locked', return_value=(self.xml, self.pins)):
            measure('full cache hit', self.root/'warm')
            self.job.install_qt(self.root, self.root, '--noarchives')
        self.assertFalse((self.root/'6.8.2/gcc_64/qtbase').exists())
        self.assertEqual((self.root/'6.8.2/gcc_64/qtimageformats').read_bytes(), b'valid')

    def test_aqt_install(self):
        self.assertEqual(importlib.metadata.version('aqtinstall'), '3.3.0')
        with patch.object(sdk, 'locked', return_value=(self.xml, self.pins)):
            self.job.install_qt(self.root, self.root)
        self.assertEqual((self.root/'6.8.2/gcc_64/qtimageformats').read_bytes(), b'valid')

    def test_tamper_before_aqt(self):
        self.pins[0].path.write_bytes(b'bad')
        with patch.object(sdk, 'locked', return_value=(self.xml, self.pins)), patch.object(self.job, 'run') as run:
            with self.assertRaises(ValueError):
                self.job.install_qt(self.root, self.root)
            run.assert_not_called()

    def test_bad_lock(self):
        item = next(iter(self.records.values()))['archives'][0]
        for bad in [dict(url=item['url'].replace('qt.io', 'invalid')), dict(url=item['url'] + '/../file.7z'),
                    dict(sha256='f'), dict(bytes=1)]:
            with patch.dict(item, bad), self.assertRaises(ValueError):
                sdk.resolve(self.host, self.records, self.root)

    def test_unconfigured(self):
        self.job.env.clear()
        with patch.object(self.job, 'run') as run:
            self.job.install_qt(self.root, self.root)
            run.assert_called_once_with([sys.executable, '-m', 'aqt', 'install-qt', 'linux', 'desktop',
                                         '6.8.2', 'linux_gcc_64', '-O', self.root, '--modules',
                                         'qtimageformats'], cwd=self.root)


if __name__ == '__main__':
    unittest.main()
