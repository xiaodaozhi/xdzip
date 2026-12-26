#!/usr/bin/env python3
"""Check version contract boundaries without touching repository metadata."""
import io
import json
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from build_identity import source_identity

ROOT = Path(__file__).resolve().parents[1]
class VersionTests(unittest.TestCase):
    def evaluate(self, value):
        module = runpy.run_path(str(ROOT / 'scripts/sync-version.py'))
        with TemporaryDirectory() as temp:
            (Path(temp) / 'VERSION.json').write_text(json.dumps(value))
            module['version_info'].__globals__['ROOT'] = Path(temp)
            return module['version_info']()
    @unittest.skipUnless(shutil.which('cmake'), 'CMake is unavailable')
    def test_archive_without_git_has_unknown_provenance(self):
        with TemporaryDirectory() as temp:
            subprocess.run(['cmake', '-DXDZIP_GIT=OFF', f'-DXDZIP_SOURCE_DIR={ROOT}',
                f'-DXDZIP_OUTPUT_DIR={temp}', '-DXDZIP_DISPLAY_VERSION=1.2.3-dev.2',
                '-DXDZIP_BUILD_NUMBER=2', '-DXDZIP_CHANNEL=development', '-DXDZIP_CONFIGURATION=Debug',
                '-P', str(ROOT/'cmake/BuildVersion.cmake')], check=True, capture_output=True)
            header=(Path(temp)/'BuildVersion.h').read_text()
            self.assertIn('#define XDZIP_REVISION "unknown"', header)
            self.assertIn('#define XDZIP_DIRTY false', header)
    @unittest.skipUnless(shutil.which('cmake') and shutil.which('git'), 'CMake/Git are unavailable')
    def test_source_archive_does_not_inherit_parent_repository(self):
        (ROOT/'build').mkdir(exist_ok=True)
        with TemporaryDirectory(dir=ROOT/'build') as temp:
            source=Path(temp)/'source';(source/'cmake').mkdir(parents=True)
            shutil.copyfile(ROOT/'cmake/BuildVersion.h.in',source/'cmake/BuildVersion.h.in')
            output=Path(temp)/'output'
            subprocess.run(['cmake', f'-DXDZIP_SOURCE_DIR={source}', f'-DXDZIP_OUTPUT_DIR={output}',
                '-DXDZIP_DISPLAY_VERSION=1.2.3-dev.2', '-DXDZIP_BUILD_NUMBER=2',
                '-DXDZIP_CHANNEL=development', '-DXDZIP_CONFIGURATION=Debug',
                '-P',str(ROOT/'cmake/BuildVersion.cmake')],check=True,capture_output=True)
            self.assertIn('#define XDZIP_REVISION "unknown"',(output/'BuildVersion.h').read_text())
    @unittest.skipUnless(shutil.which('git'), 'Git is unavailable')
    def test_source_identity_tracks_untracked_unicode_paths_and_commit_changes(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)

            def git(*args):
                return subprocess.check_output(['git', *args], cwd=root, text=True).strip()

            def commit(title):
                git('add', '.')
                git('-c', 'user.name=Build identity test', '-c', 'user.email=ci@example.invalid',
                    'commit', '-qm', title)

            git('init', '-q')
            path = root / '版本 示例.txt'
            path.write_text('baseline', encoding='utf-8')
            commit('baseline')
            baseline = source_identity(root)
            self.assertEqual(baseline, {'revision': git('rev-parse', '--short=12', 'HEAD'), 'dirty': False})
            note = root / '未跟踪 文件.txt'
            note.write_text('new', encoding='utf-8')
            self.assertEqual(source_identity(root), {**baseline, 'dirty': True})
            note.unlink()
            self.assertEqual(source_identity(root), baseline)
            path.write_text('changed', encoding='utf-8')
            commit('changed')
            self.assertNotEqual(source_identity(root)['revision'], baseline['revision'])
            self.assertFalse(source_identity(root)['dirty'])
    def test_dependency_versions_are_preserved(self):
        module = runpy.run_path(str(ROOT / 'scripts/sync-version.py'))
        source = '[package]\nname = "example"\nversion = "0.1.0"\n[dependencies.other]\nversion = "2.3.4"\n'
        result = module['set_version'](source, 'package', 'version.workspace = true')
        self.assertIn('version.workspace = true', result)
        self.assertIn('[dependencies.other]\nversion = "2.3.4"', result)
    def test_channel_mapping(self):
        for channel, suffix in [('development','-dev.2'),('alpha','-alpha.2'),('beta','-beta.2'),('rc','-rc.2'),('stable','')]:
            with self.subTest(channel=channel):
                self.assertEqual(self.evaluate(dict(version='1.2.3',channel=channel,build=2))['display_version'],'1.2.3'+suffix)
    def test_prerelease_sequence_is_independent(self):
        self.assertEqual(self.evaluate(dict(version='0.1.0',channel='alpha',build=14,prerelease_number=1))['display_version'], '0.1.0-alpha.1')
        for value in [0, True, '1', 65536]:
            with self.assertRaises(ValueError):
                self.evaluate(dict(version='0.1.0',channel='alpha',build=14,prerelease_number=value))
    def test_reject_invalid_os_and_semver_values(self):
        for key,value in [('version','01.2.3'),('version','1.2'),('version','65536.0.0'),('version','1.2.3-beta'),('build',0),('build',65536),('build',True),('build',1.5),('channel','release')]:
            with self.subTest(key=key,value=value):
                data=dict(version='1.2.3',channel='development',build=1);data[key]=value
                with self.assertRaises(ValueError): self.evaluate(data)
    def test_bump(self):
        bump = runpy.run_path(str(ROOT/'scripts/sync-version.py'))['bump']
        original = self.evaluate(dict(version='1.2.9', channel='stable', build=41))
        for level, expected in [('patch', '1.2.10'), ('minor', '1.3.0'), ('major', '2.0.0')]:
            self.assertEqual(bump(original, level), dict(version=expected, channel='stable', build=42))
        preview = dict(original, channel='alpha', prerelease_number=3)
        self.assertEqual(bump(preview, 'minor'), dict(version='1.3.0', channel='alpha',
                                                      prerelease_number=1, build=42))
        for change in [dict(version='1.2.65535'), dict(build=65535)]:
            with self.assertRaises(ValueError):
                bump(dict(original, **change), 'patch')


@unittest.skipUnless(shutil.which('git') and sys.version_info >= (3, 11), 'Requires Git and Python 3.11')
class CommitTests(unittest.TestCase):
    def setUp(self):
        temporary = TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.git('init', '-q', '-b', 'main')
        self.git('config', 'user.name', 'Version test')
        self.git('config', 'user.email', 'ci@example.invalid')
        self.git('config', 'core.autocrlf', 'false')
        self.metadata('1.2.9', 9)
        self.commit('baseline')
        self.base = self.git('rev-parse', 'HEAD')

    def git(self, *args):
        return subprocess.check_output(['git', *args], cwd=self.root, text=True).strip()

    def write(self, name, text):
        path = self.root/name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding='utf-8')

    def metadata(self, version, build):
        self.write('VERSION.json', json.dumps(dict(version=version, build=build, channel='stable')))
        self.write('Cargo.toml', f'[workspace.package]\nversion = "{version}"\n')
        self.write('Cargo.lock', f'[[package]]\nname = "xdzip-cli"\nversion = "{version}"\n')

    def commit(self, message):
        self.git('add', '.')
        self.git('commit', '-qm', message)

    def check(self, error=None, *, release=None, candidate=False):
        args = ['--release-tag', release] if release else [self.base]
        if candidate:
            args = ['--release-candidate']
        result = subprocess.run([sys.executable, ROOT/'scripts/check-version-commits.py', *args],
                                cwd=self.root, text=True, capture_output=True)
        if error:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(error, result.stderr)
        else:
            self.assertEqual(result.returncode, 0, result.stderr)

    def test_exemptions_and_mixed_change_cannot_defer_bump(self):
        for path in ['README.md', 'scripts/publish-release.py', '.github/workflows/release.yml',
                     'apps/desktop/tests/test.cpp', 'crates/xdzip-cli/src/args_tests.rs']:
            self.write(path, 'non-functional')
        self.commit('maintenance')
        self.write('crates/xdzip-cli/src/lib.rs', '// explanation')
        self.commit('explain code\n\nNo-Product-Change: comment only')
        self.check()
        self.write('apps/desktop/ui/Theme.qml', 'ui')
        self.write('README.md', 'update')
        self.commit('fix')
        self.metadata('1.2.10', 10)
        self.commit('too late')
        self.check('functional commit')

    def test_stale_lockfile(self):
        self.write('crates/xdzip-cli/src/lib.rs', 'feature')
        self.metadata('1.3.0', 10)
        self.write('Cargo.lock', '[[package]]\nname = "xdzip-cli"\nversion = "1.2.9"\n')
        self.commit('feature')
        self.check('Cargo.lock')

    def test_release_maintenance_cannot_bump_even_with_derived_cargo_changes(self):
        self.metadata('1.2.10', 10)
        self.write('release-notes/1.2.10.md', 'notes')
        self.write('.github/workflows/release.yml', 'workflow')
        self.write('apps/desktop/tests/view.cpp', 'test')
        self.commit('prepare release')
        self.check('without a product change')

    def test_version_only_and_false_promotion(self):
        self.metadata('1.2.10', 10)
        self.commit('bump')
        self.check('without a product change')
        self.git('commit', '--amend', '-qm', 'bump\n\nVersion-Reason: channel-promotion')
        self.check('channel-promotion')

    def test_real_cargo_dependency_change_counts(self):
        self.metadata('1.2.10', 10)
        with (self.root/'Cargo.lock').open('a') as lock:
            lock.write('[[package]]\nname = "dep"\nversion = "1.2.10"\nsource = "registry"\n')
        self.commit('dependency change')
        self.check()
        with (self.root/'Cargo.toml').open('a') as manifest:
            manifest.write('[workspace.dependencies]\ndep = "2"\n')
        self.commit('unversioned dependency change')
        self.check('functional commit')

    def test_release_replays_the_origin_through_later_maintenance(self):
        self.metadata('1.2.10', 10)
        self.commit('bump')
        self.write('README.md', 'docs')
        self.commit('notes')
        self.check('without a product change', candidate=True)
        self.write('VERSION.json', json.dumps(dict(version='1.2.10', build=10, channel='stable'), indent=2))
        self.commit('reformat')
        self.git('tag', 'v1.2.10')
        self.check('without a product change', release='v1.2.10')

    def test_release_retries_preserve_the_reviewed_identity(self):
        self.write('apps/desktop/a.cpp', 'fix')
        self.metadata('1.2.10', 10)
        self.commit('fix')
        self.write('scripts/publish-release.py', 'retry')
        self.commit('maintenance')
        self.check(candidate=True)
        self.git('tag', 'v1.2.10')
        for _ in range(2):
            self.check(release='v1.2.10')
        self.check('release tag', release='v1.2.11')
        self.write('README.md', 'later edit')
        self.commit('later')
        self.check('release tag', release='v1.2.10')

    def test_browser_ctest_deadline_does_not_bump_the_product(self):
        path = 'apps/desktop/CMakeLists.txt'
        self.write(path, 'set_tests_properties(qt_zip_browser PROPERTIES TIMEOUT 240)\n')
        self.commit('baseline CTest entry\n\nNo-Product-Change: test configuration')
        self.write(path, '# Finish the complete browser suite.\n'
                         'set_tests_properties(qt_zip_browser PROPERTIES TIMEOUT 300)\n')
        self.commit('adjust the CTest deadline')
        self.check()
        self.write(path, 'set_tests_properties(qt_zip_browser PROPERTIES TIMEOUT 330)\n'
                         'target_compile_definitions(xdzip PRIVATE PRODUCT_SETTING=1)\n')
        self.commit('also change a product build input')
        self.check('functional commit')

    def test_build_cannot_be_reused(self):
        self.metadata('1.2.10', 9)
        self.commit('reuse build')
        self.check('advance both')

    def test_channel_promotion_requires_a_higher_build_but_keeps_base_version(self):
        self.write('apps/desktop/a.cpp', 'feature')
        self.metadata('1.3.0-rc.1', 10)
        self.write('VERSION.json', json.dumps(dict(version='1.3.0', channel='rc', build=10,
                                                    prerelease_number=1)))
        self.commit('candidate')
        self.metadata('1.3.0', 11)
        self.commit('promote to stable')
        self.check('without a product change')
        self.git('commit', '--amend', '-qm', 'promote\n\nVersion-Reason: channel-promotion')
        self.check()

    def test_reissue_requires_publication_and_a_matching_ancestor(self):
        gate = runpy.run_path(str(ROOT/'scripts/check-version-commits.py'))
        check = gate['check_commit']
        self.git('tag', 'v1.2.9')
        self.metadata('1.2.10', 10)
        self.commit('reissue\n\nVersion-Reason: release-reissue')
        tip = self.git('rev-parse', 'HEAD')
        state = dict(tag_name='v1.2.9', draft=False, prerelease=False, published_at='2026-01-01T00:00:00Z')
        with patch.dict(check.__globals__, git=self.git):
            for override in [dict(draft=True), dict(tag_name='v1.2.8'), dict(published_at=None)]:
                with self.subTest(override=override), patch.dict(
                        check.__globals__, urlopen=lambda *a, **kw: io.StringIO(json.dumps(state | override))):
                    with self.assertRaisesRegex(ValueError, 'published GitHub release'):
                        check(tip, [self.base])
            with patch.dict(check.__globals__, urlopen=lambda *a, **kw: io.StringIO(json.dumps(state))):
                check(tip, [self.base])
                self.git('tag', '-f', 'v1.2.9', tip)
                with self.assertRaisesRegex(ValueError, 'previous identity'):
                    check(tip, [self.base])

    def test_functional_commit_cannot_skip_versions_or_claim_an_exception(self):
        self.write('apps/desktop/a.cpp', 'fix')
        self.metadata('1.2.11', 10)
        self.commit('skip patch')
        self.check('once')
        self.git('commit', '--amend', '-qm', 'skip patch\n\nVersion-Reason: release-reissue')
        self.check('only for non-functional')
        self.git('commit', '--amend', '-qm', 'skip patch\n\nNo-Product-Change: docs')
        self.check('No-Product-Change')

    def test_parallel_bumps_need_a_new_identity_even_on_clean_merge(self):
        self.git('switch', '-qc', 'topic')
        self.write('apps/desktop/a.cpp', 'a')
        self.metadata('1.2.10', 10)
        self.commit('topic')
        self.git('switch', '-q', 'main')
        self.write('crates/xdzip-cli/src/lib.rs', 'b')
        self.metadata('1.2.10', 10)
        self.commit('main')
        self.git('merge', '--no-ff', '-qm', 'merge', 'topic')
        self.check('functional commit')
        self.metadata('1.2.11', 11)
        self.git('add', '.')
        self.git('commit', '-q', '--amend', '--no-edit')
        self.check()

    def test_one_sided_merge_does_not_double_bump(self):
        self.git('switch', '-qc', 'topic')
        self.metadata('1.3.0', 10)
        self.write('crates/xdzip-cli/src/lib.rs', 'feature')
        self.commit('feature')
        self.git('switch', '-q', 'main')
        self.write('README.md', 'docs')
        self.commit('docs')
        self.git('merge', '--no-ff', '-qm', 'merge', 'topic')
        self.check()
        self.metadata('1.3.1', 11)
        self.git('add', '.')
        self.git('commit', '-q', '--amend', '--no-edit')
        self.check('merge must retain')

if __name__ == '__main__':unittest.main()
