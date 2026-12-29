"""Recreate the checkout, exercise real CMake/CTest, stub only the macOS toolchain."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import intel_checkpoint as checkpoint
from release_protocol import sha256


class IntelCheckpoint(unittest.TestCase):
    def command(self, *args):
        return subprocess.check_output(args, cwd=self.root, text=True, stderr=subprocess.STDOUT).strip()

    def bind(self, root):
        build = root/'build'
        store = build/'intel-checkpoint'
        return patch.multiple(checkpoint, ROOT=root, BUILD=build, STORE=store, DESKTOP=build/'desktop',
                              ARCHIVE=store/'desktop.tar.gz', RECEIPT=store/'checkpoint.json')

    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        self.base = Path(stack.enter_context(tempfile.TemporaryDirectory())).resolve()
        self.root = self.base/'fresh runner'
        self.root.mkdir()
        for name in ['VERSION.json', 'scripts/qt-license-sources.json']:
            (self.root/name).parent.mkdir(exist_ok=True)
            shutil.copyfile(checkpoint.ROOT/name, self.root/name)
        (self.root/'.gitignore').write_text('/build/\n')
        (self.root/'fixture.c').write_text('int main(void) { return 0; }')
        (self.root/'CMakeLists.txt').write_text("""cmake_minimum_required(VERSION 3.16)
project(checkpoint C)
enable_testing()
add_executable(xdzip-browser-tests fixture.c)
set_target_properties(xdzip-browser-tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/apps/desktop")
add_test(NAME qt_zip_browser COMMAND xdzip-browser-tests)
set_tests_properties(qt_zip_browser PROPERTIES TIMEOUT 900)
add_executable(xdzip-bridge-probe fixture.c)
set_target_properties(xdzip-bridge-probe PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/tools/bridge-probe")
add_test(NAME bridge_ownership_shutdown COMMAND xdzip-bridge-probe)
""")
        self.command('git', 'init', '-q')
        self.command('git', 'add', '.')
        self.command('git', '-c', 'user.name=Fixture', '-c', 'user.email=test@example.invalid', 'commit', '-qm', 'fixture')
        revision = self.command('git', 'rev-parse', 'HEAD')
        self.command('cmake', '-S', '.', '-B', 'build/desktop', '-DCMAKE_BUILD_TYPE=Release',
                     '-DCMAKE_OSX_ARCHITECTURES:STRING=x86_64', '-G', 'Ninja')
        self.command('cmake', '--build', 'build/desktop')
        stack.enter_context(self.bind(self.root))
        stack.enter_context(patch.object(checkpoint.release, 'ROOT', self.root))
        self.tools = dict(qt={'version': '6.8.2'}, compiler='fixture-clang')
        stack.enter_context(patch.object(checkpoint, 'toolchain', return_value=self.tools))
        output = self.base/'outputs'
        stack.enter_context(patch.dict(os.environ, GITHUB_ACTIONS='true', GITHUB_REPOSITORY='fixture/xdzip',
                                      GITHUB_RUN_ID='123', GITHUB_RUN_ATTEMPT='1', GITHUB_SHA=revision,
                                      CHECKPOINT_REVISION=revision, GITHUB_REF='refs/heads/ci/probe',
                                      CHECKPOINT_KIND='candidate', CHECKPOINT_TAG='', XDZIP_DEPENDENCY_MODE='auto',
                                      GITHUB_OUTPUT=str(output), CHECKPOINT_ID='456', CHECKPOINT_DIGEST='1'*64))
        desktop = checkpoint.DESKTOP
        app = desktop/'apps/desktop/xdzip.app/Contents/MacOS/xdzip'
        font = desktop/'generated/fonts/manifest.json'
        for file in (app, font):
            file.parent.mkdir(parents=True)
            file.write_bytes(b'fixture')
        (desktop/'desktop-build.json').write_text(json.dumps(dict(
            status='passed', source=dict(revision=revision, dirty=False, fingerprint=checkpoint.key('')),
            qt_sdk=self.tools['qt'], platform='macos', configuration='Release', macos_handler_rank='Alternate',
            product_sha256=sha256(app), cmake_cache_sha256=sha256(desktop/'CMakeCache.txt'),
            font_manifest_sha256=sha256(font))))
        self.binary = desktop/'apps/desktop/xdzip-browser-tests'
        self.digest = sha256(self.binary)
        cargo = desktop/'tools/bridge-probe/cargo/release/build/cxxbridge'
        cargo.mkdir(parents=True)
        for name, target in {
            'absolute.rs': self.root/'fixture.c',
            'relative.rs': os.path.relpath(self.root/'fixture.c', cargo),
            'outside.rs': self.base/'external.rs',
            'dangling.rs': 'absent.rs',
            'loop.rs': 'loop.rs',
        }.items():
            (cargo/name).symlink_to(target)
        checkpoint.pack()
        results = dict(line.split('=') for line in output.read_text().splitlines())
        os.environ.update(CHECKPOINT_RECEIPT=results['receipt'], CHECKPOINT_ATTEMPT=results['attempt'],
                          GITHUB_RUN_ATTEMPT='2')
        self.prior = self.base/'producer'
        self.root.rename(self.prior)
        subprocess.run(['git', 'clone', '--local', '-q', self.prior, self.root], check=True)
        shutil.copytree(self.prior/'build/intel-checkpoint', checkpoint.STORE)
        (self.root/'build/review').mkdir()

    def test_ctest_after_fresh_checkout_without_compiler(self):
        checkpoint.restore()
        self.assertFalse((checkpoint.DESKTOP/'build.ninja').exists())
        self.assertFalse((checkpoint.DESKTOP/'tools/bridge-probe/cargo').exists())
        self.assertEqual(sha256(self.binary), self.digest)
        results = self.command('ctest', '--test-dir', 'build/desktop', '--no-tests=error')
        self.assertIn('100% tests passed, 0 tests failed out of 2', results)
        self.assertIn('bridge_ownership_shutdown', results)
        with self.assertRaises(ValueError):
            checkpoint.restore()

    def test_wrong_environment(self):
        for delta in [dict(GITHUB_RUN_ID='124'), dict(CHECKPOINT_ATTEMPT='2'), dict(CHECKPOINT_ATTEMPT=''),
                      dict(GITHUB_RUN_ATTEMPT='0'), dict(CHECKPOINT_KIND='formal'), dict(CHECKPOINT_TAG='v0'),
                      dict(GITHUB_REF='refs/heads/other'), dict(GITHUB_SHA='2'*40), dict(CHECKPOINT_RECEIPT='0'*64),
                      dict(CHECKPOINT_REVISION='3'*40), dict(XDZIP_DEPENDENCY_MODE='cold')]:
            with self.subTest(delta=delta), patch.dict(os.environ, delta), self.assertRaises(ValueError):
                checkpoint.restore()
        for delta in [dict(compiler='other'), dict(qt={'version': '6.9.0'})]:
            with patch.dict(self.tools, delta), self.assertRaises(ValueError):
                checkpoint.restore()
        with patch.object(checkpoint, 'ROOT', self.base/'other'), self.assertRaises(ValueError):
            checkpoint.restore()
        with checkpoint.ARCHIVE.open('ab') as stream:
            stream.write(b'changed')
        with self.assertRaises(ValueError):
            checkpoint.restore()
        self.assertFalse(checkpoint.DESKTOP.exists())

    def test_retained_tree_still_rejects_links(self):
        checkpoint.restore()
        store = self.root/'build/repacked'
        path = checkpoint.DESKTOP/'tools/bridge-probe/unexpected-link'
        path.symlink_to(self.root/'fixture.c')
        with patch.multiple(checkpoint, STORE=store, ARCHIVE=store/'desktop.tar.gz'), \
                self.assertRaisesRegex(ValueError, 'Unsupported checkpoint entry'):
            checkpoint.pack()

    def test_other_checkout_cannot_run_absolute_ctest_paths(self):
        other = self.base/'different checkout'
        shutil.copytree(self.prior/'build/desktop', other, symlinks=True)
        self.assertIn(str(self.root), (other/'CTestTestfile.cmake').read_text())
        result = subprocess.run(['ctest', '--test-dir', other, '--no-tests=error'],
                                text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('Unable to find executable', result.stdout)


if __name__ == '__main__':
    unittest.main()
