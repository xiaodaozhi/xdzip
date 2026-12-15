#!/usr/bin/env python3
"""Cross-platform orchestration contracts, without installing or deploying tools."""
import contextlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import desktop
import install_rust


class WorkflowTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        self.addCleanup(patch.stopall)
        # Tests simulating a local Mac must not inherit the host runner's CI
        # policy. The explicit CI guard cases below set CI=true themselves.
        patch.dict(os.environ, {'CI': '', 'XDZIP_MACOS_INTEL_CI': '0'}).start()
        patch.object(desktop, 'ROOT', self.root).start()
        self.network_identity = {'variant': 'owned-fixture', 'inputs_sha256': '1'*64,
                                 'core_sha256': '2'*64, 'network_sha256': '3'*64}
        patch.object(desktop, 'qt_network_identity', return_value=self.network_identity).start()
        patch.object(desktop, 'qt_image_identity', return_value={
            'variant': 'owned-image-fixture', 'recipe_sha256': '4'*64,
            'module_sha256': {'libpng': '5'*64, 'libtiff': '6'*64}}).start()
        self.qt = self.root/'sdk'
        for name in ['qmake', 'qmake.exe']:
            path = self.qt/'bin'/name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b'pinned qmake fixture')
        self.args = desktop.parser().parse_args([
            'build', '--qt-prefix', str(self.qt),
            '--build-dir', str(self.root/'build/native'),
            '--output-dir', str(self.root/'build/package'),
            '--tools-dir', str(self.root/'tools'),
        ])
        self.source = {'revision': 'a'*40, 'dirty': False, 'fingerprint': 'b'*64}

    def workflow(self, system='macos'):
        return desktop.Workflow(self.args, system=system)

    def receipt(self, workflow):
        workflow.build.mkdir(parents=True, exist_ok=True)
        workflow.app.parent.mkdir(parents=True, exist_ok=True)
        workflow.app.write_bytes(b'product')
        (workflow.build/'CMakeCache.txt').write_bytes(b'compiler + qt + settings')
        font = workflow.build/'generated/fonts/manifest.json'
        font.parent.mkdir(parents=True, exist_ok=True)
        font.write_bytes(b'owned font generation identity')
        receipt = {'status': 'passed', 'source': self.source, 'platform': workflow.system,
                   'configuration': 'Release', 'qt_sdk': workflow.sdk_identity(),
                   'product_sha256': desktop.digest(workflow.app),
                   'cmake_cache_sha256': desktop.digest(workflow.build/'CMakeCache.txt'),
                   'font_manifest_sha256': desktop.digest(font),
                   'macos_handler_rank': 'Alternate'}
        (workflow.build/'desktop-build.json').write_text(json.dumps(receipt))
        (workflow.build/'desktop-test.json').write_text(json.dumps({
            'status': 'passed', 'source': self.source,
            'product_sha256': receipt['product_sha256']}))
        return receipt

    def test_no_ci_environment_is_required(self):
        with patch.dict(os.environ, {}, clear=True):
            workflow = self.workflow('linux')
        self.assertEqual(workflow.args.configuration, 'Release')
        self.assertEqual(workflow.build, self.root/'build/native')
        self.assertEqual(workflow.runtime, self.root/'build/package/linux')
        self.assertNotIn('RUNNER_TEMP', workflow.env)

    def test_default_toolchain_is_shared_under_build(self):
        args = desktop.parser().parse_args([
            'doctor', '--build-dir', str(self.root/'build/doctor'),
            '--output-dir', str(self.root/'build/output'),
        ])
        workflow = desktop.Workflow(args, system='linux')
        self.assertEqual(workflow.qt, self.root/'build/toolchain/Qt/6.8.2/gcc_64')
        self.assertEqual(workflow.tools, self.root/'build/toolchain/desktop-tools')

    def test_requested_rust_install_precedes_prepare_preflight(self):
        workflow = self.workflow('linux')
        workflow.args.install_rust = True
        workflow.args.install_qt = False
        workflow.args.packaging = False
        events = []
        with patch.object(desktop, 'install_rust', side_effect=lambda **kwargs: events.append('install')), \
                patch.object(workflow, 'run',
                             side_effect=lambda command, **kwargs: events.append(
                                 ('run', [str(value) for value in command]))), \
                patch.object(workflow, 'doctor',
                             side_effect=lambda stage: events.append(('doctor', stage))), \
                patch.object(workflow, 'script',
                             side_effect=lambda name, *args, **kwargs: events.append(
                                 ('script', name))):
            workflow.prepare()
        self.assertEqual(events[0], 'install')
        self.assertLess(events.index(('doctor', 'prepare')), events.index(('doctor', 'build')))

    def test_rust_install_retries_only_transient_downloads_with_identical_inputs(self):
        dns = subprocess.CompletedProcess([], 1, stderr='client error (Connect): dns error: failed to lookup address')
        bad = subprocess.CompletedProcess([], 1, stderr='checksum failed')
        ok = subprocess.CompletedProcess([], 0, stderr='')
        for results, waits, minimal in [([dns, ok], [5], False), ([dns] * 3, [5, 15], True),
                                        ([bad], [], False), ([ok], [], True)]:
            with (self.subTest(waits=waits, minimal=minimal),
                  patch.object(install_rust.shutil, 'which', return_value='rustup'),
                  patch.object(install_rust.subprocess, 'run', side_effect=results) as run,
                  patch.object(install_rust.time, 'sleep') as sleep,
                  contextlib.redirect_stderr(io.StringIO())):
                if results[-1].returncode:
                    with self.assertRaises(ValueError):
                        install_rust.install(minimal=minimal)
                else:
                    install_rust.install(minimal=minimal)
                self.assertEqual([c.args[0] for c in sleep.call_args_list], waits)
                command = ['rustup', 'toolchain', 'install', install_rust.locked_rust_version(), '--profile', 'minimal']
                if not minimal:
                    command += ['--component', 'rustfmt', '--component', 'clippy']
                self.assertEqual([c.args[0] for c in run.call_args_list], [command] * len(results))

    def test_candidate_network_preparation_keeps_the_token_scoped_and_probe_stops(self):
        for mode, probe, system in (('auto', True, 'windows'), ('auto', False, 'macos'),
                                    ('cold', True, 'macos'), ('cold', False, 'windows'),
                                    ('cold', False, 'linux')):
            with self.subTest(mode=mode, probe=probe, system=system):
                with patch.dict(os.environ, {'XDZIP_RELEASE_QT_NETWORK_TOKEN': 'test-token'}):
                    workflow = self.workflow(system)
                    self.assertNotIn('XDZIP_RELEASE_QT_NETWORK_TOKEN', os.environ)
                workflow.args.qt_network_mode = mode
                workflow.args.qt_network_only = probe
                with patch.object(workflow, 'doctor'), patch.object(workflow, 'prepare_tools_and_qt'), \
                        patch.object(workflow, 'script') as script, patch.object(workflow, 'run'), \
                        patch.object(workflow, 'sdk_identity'):
                    result = workflow.prepare()
                calls = script.call_args_list
                names = [call.args[0] for call in calls]
                if mode == 'auto' or probe:
                    self.assertEqual(names[:2], ['ui-fonts.py', 'ci-qt-network.py'])
                    self.assertEqual(calls[1].args[-2:], ('--mode', mode))
                    expected_token = 'test-token' if mode == 'auto' else workflow.env.get('GITHUB_TOKEN')
                    self.assertEqual(calls[1].kwargs['env'].get('GITHUB_TOKEN'), expected_token)
                else:
                    self.assertEqual(names[:2], ['ui-fonts.py', 'prepare-qt-network.py'])
                self.assertNotIn('XDZIP_RELEASE_QT_NETWORK_TOKEN', workflow.env)
                for index, call in enumerate(calls):
                    if index != 1 or mode != 'auto':
                        self.assertNotEqual(call.kwargs.get('env', {}).get('GITHUB_TOKEN'), 'test-token')
                if probe:
                    self.assertEqual(len(calls), 2)
                    self.assertEqual(result, {'qt_network_sha256': self.network_identity['network_sha256']})
                else:
                    self.assertEqual(names[2], 'qt_image_security.py')

    def test_existing_sdk_adds_image_formats_without_downloading_the_base_again(self):
        workflow = self.workflow('linux')
        workflow.qt = self.root/'build/toolchain/Qt/6.8.2/gcc_64'
        (workflow.qt/'bin').mkdir(parents=True)
        (workflow.qt/'bin/qmake').write_bytes(b'owned qmake')
        workflow.args.install_qt = True
        workflow.args.install_rust = False
        workflow.args.packaging = False
        commands = []
        with patch.object(workflow, 'run', side_effect=lambda command, **kwargs: commands.append(([str(x) for x in command], kwargs))), \
                patch.object(workflow, 'doctor'), patch.object(workflow, 'script'):
            workflow.prepare()
        downloads = [(command, kwargs) for command, kwargs in commands if 'install-qt' in command]
        self.assertEqual(len(downloads), 1)
        command, kwargs = downloads[0]
        self.assertIn('--noarchives', command)
        self.assertEqual(command[-2:], ['--modules', 'qtimageformats'])
        self.assertEqual(kwargs['cwd'], workflow.toolchain/'qt-install-tool')

    def test_explicit_qt_prefix_wins_over_environment(self):
        with patch.dict(os.environ, {'XDZIP_QT_PREFIX': '/other-sdk'}):
            self.assertEqual(self.workflow().qt, self.qt)

    def test_outputs_cannot_target_source_or_parent_directories(self):
        for directory in [self.root, self.root/'docs', self.root/'build', self.root/'dist/package', self.root.parent/'escape']:
            with self.subTest(directory=directory), self.assertRaises(ValueError):
                desktop.generated_path(directory)
        self.assertEqual(desktop.generated_path(self.root/'build/owned'), self.root/'build/owned')

    def test_test_requires_shared_build_and_rejects_mutated_inputs(self):
        workflow = self.workflow()
        with self.assertRaisesRegex(ValueError, 'shared build'):
            workflow.build_receipt()
        self.receipt(workflow)
        with patch.object(workflow, 'source', return_value=self.source):
            workflow.build_receipt()
            workflow.app.write_bytes(b'changed product')
            with self.assertRaisesRegex(ValueError, 'Product differs'):
                workflow.build_receipt()
        self.receipt(workflow)
        with patch.object(workflow, 'source', return_value={**self.source, 'dirty': True}):
            with self.assertRaisesRegex(ValueError, 'Source differs'):
                workflow.build_receipt()
        with patch.object(workflow, 'source', return_value=self.source):
            (workflow.build/'CMakeCache.txt').write_bytes(b'new compiler')
            with self.assertRaisesRegex(ValueError, 'configuration changed'):
                workflow.build_receipt()

    def test_font_generation_change_invalidates_build_receipt(self):
        workflow = self.workflow('linux')
        self.receipt(workflow)
        (workflow.build/'generated/fonts/manifest.json').write_bytes(b'changed font generation')
        with patch.object(workflow, 'source', return_value=self.source):
            with self.assertRaisesRegex(ValueError, 'UI font generation changed'):
                workflow.build_receipt()

    def test_build_receipt_rejects_different_sdk_or_configuration(self):
        workflow = self.workflow('linux')
        self.receipt(workflow)
        with patch.object(workflow, 'source', return_value=self.source):
            (self.qt/'bin/qmake').write_bytes(b'different qmake')
            with self.assertRaisesRegex(ValueError, 'Qt SDK differs'):
                workflow.build_receipt()
            self.receipt(workflow)
            workflow.args.configuration = 'Debug'
            with self.assertRaisesRegex(ValueError, 'configuration or native platform'):
                workflow.build_receipt()

    def test_network_replacement_invalidates_previous_build_receipt(self):
        workflow = self.workflow('linux')
        self.receipt(workflow)
        self.network_identity['network_sha256'] = '4'*64
        with patch.object(workflow, 'source', return_value=self.source):
            with self.assertRaisesRegex(ValueError, 'Qt SDK differs'):
                workflow.build_receipt()

    def test_cached_cmake_sdk_cannot_silently_use_a_different_prefix(self):
        workflow = self.workflow('linux')
        workflow.build.mkdir(parents=True)
        cache = workflow.build/'CMakeCache.txt'
        cache.write_text('Qt6_DIR:PATH='+str(self.qt/'lib/cmake/Qt6')+'\n')
        workflow.check_cached_sdk(configured=True)
        cache.write_text('Qt6_DIR:PATH='+str(self.root/'other-sdk/lib/cmake/Qt6')+'\n')
        with self.assertRaisesRegex(ValueError, 'different Qt SDK'):
            workflow.check_cached_sdk()
        cache.write_text('CMAKE_BUILD_TYPE:STRING=Release\n')
        with self.assertRaisesRegex(ValueError, 'does not declare'):
            workflow.check_cached_sdk(configured=True)

    def test_macos_ci_blocks_packaging_before_any_tool_or_copy(self):
        workflow = self.workflow()
        with patch.dict(os.environ, {'CI': 'true'}), patch.object(workflow, 'doctor') as doctor:
            with self.assertRaisesRegex(ValueError, 'must not deploy'):
                workflow.package()
            doctor.assert_not_called()
        with patch.dict(os.environ, {'CI': 'true'}), patch.object(workflow, 'doctor') as doctor:
            with self.assertRaisesRegex(ValueError, 'does not validate'):
                workflow.verify()
            doctor.assert_not_called()

    def test_package_rejects_dirty_source_before_licensing_or_deployment(self):
        workflow = self.workflow('windows')
        with patch.object(workflow, 'source', return_value={**self.source, 'dirty': True}), \
                patch.object(workflow, 'script') as script:
            with self.assertRaisesRegex(ValueError, 'clean source'):
                workflow.package()
            script.assert_not_called()
        self.assertFalse(workflow.runtime.exists())

    def test_windows_debug_package_fails_before_deployment(self):
        workflow = self.workflow('windows')
        workflow.args.configuration = 'Debug'
        with patch.object(workflow, 'script') as script:
            with self.assertRaisesRegex(ValueError, 'Debug Qt deployment'):
                workflow.package_preflight()
            script.assert_not_called()

    def test_missing_environment_blocks_packaging_before_any_copy(self):
        workflow = self.workflow('linux')
        self.receipt(workflow)
        failed = {'status': 'failed', 'checks': [{'name': 'tool.cargo', 'status': 'failed', 'hint': 'Restore Rust PATH'}]}
        with patch.object(workflow, 'source', return_value=self.source), \
                patch.object(desktop, 'check_environment', return_value=failed), \
                patch.object(workflow, 'script') as script, contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(ValueError, 'preflight failed'):
                workflow.package()
            script.assert_not_called()
        self.assertFalse(workflow.runtime.exists())

    def test_intel_package_requires_release_distribution(self):
        workflow = self.workflow()
        with patch.dict(os.environ, {'XDZIP_MACOS_INTEL_CI': '1'}):
            with self.assertRaisesRegex(ValueError, 'dedicated release path'):
                workflow.package_preflight()

    def test_macos_package_requires_explicit_alternate_build(self):
        workflow = self.workflow()
        receipt = self.receipt(workflow)
        receipt['macos_handler_rank'] = 'None'
        (workflow.build/'desktop-build.json').write_text(json.dumps(receipt))
        with patch.object(workflow, 'source', return_value=self.source), \
                patch.object(workflow, 'doctor'), patch.object(workflow, 'script') as script:
            with self.assertRaisesRegex(ValueError, 'Alternate'):
                workflow.package()
            script.assert_not_called()

    def test_package_requires_tests_from_the_same_build(self):
        workflow = self.workflow('linux')
        self.receipt(workflow)
        (workflow.build/'desktop-test.json').unlink()
        with patch.object(workflow, 'source', return_value=self.source), patch.object(workflow, 'doctor') as doctor:
            with self.assertRaisesRegex(ValueError, 'Run test'):
                workflow.package_preflight()
            doctor.assert_not_called()

    def test_deployment_audit_cannot_resolve_runtime_from_sdk_environment(self):
        workflow = self.workflow('linux')
        workflow.env.update(QT_PLUGIN_PATH=str(self.qt/'plugins'), QML_IMPORT_PATH=str(self.qt/'qml'))
        with patch.object(workflow, 'script') as script:
            workflow.audit_runtime()
        for call in script.call_args_list:
            env = call.kwargs['env']
            for name in ['LD_LIBRARY_PATH', 'QT_PLUGIN_PATH', 'QML_IMPORT_PATH']:
                self.assertNotIn(name, env)
            self.assertNotIn(str(self.qt/'bin'), env['PATH'].split(os.pathsep))

    def test_windows_notice_merge_preserves_deployer_runtime_materials(self):
        workflow = self.workflow('windows')
        self.receipt(workflow)
        (workflow.app.parent/'xdzip-update-helper.exe').write_bytes(b'updater fixture')
        (workflow.app.parent/'xdzip-native-codec.exe').write_bytes(b'codec fixture')
        (workflow.app.parent/'xdzip-image-preview.exe').write_bytes(b'image worker fixture')
        (workflow.app.parent/'xdzip-association.exe').write_bytes(b'association fixture')
        (workflow.app.parent/'xdzip-shell.dll').write_bytes(b'shell extension fixture')
        (workflow.app.parent/'cli').mkdir()
        (workflow.app.parent/'cli/xdzip.exe').write_bytes(b'CLI fixture')
        notices = workflow.output/'notices'
        notices.mkdir(parents=True)
        (notices/'source-license.txt').write_text('source')
        from association_types import WINDOWS_ICONS
        for icon_id in WINDOWS_ICONS.values():
            icon = self.root/'design/assets/file-associations'/f'xdzip-{icon_id}.ico'
            icon.parent.mkdir(parents=True, exist_ok=True)
            icon.write_bytes(b'fixture icon')

        def deploy(name, *args):
            self.assertEqual(name, 'deploy_windows.py')
            crt = workflow.runtime/'share/notices/Microsoft-VC-runtime'
            crt.mkdir(parents=True)
            (crt/'LICENSE.txt').write_text('CRT notice')
            (crt.parent/'Windows-runtime-NOTICE.txt').write_bytes(b'\xef\xbb\xbfbilingual notice')

        def audit():
            (workflow.output/'deployment-audit.json').write_text('{}')

        with patch.object(workflow, 'notices', return_value=notices), patch.object(workflow, 'script', side_effect=deploy), \
                patch.object(workflow, 'audit_runtime', side_effect=audit), patch.object(workflow, 'source', return_value=self.source):
            workflow.runtime_package()
        self.assertEqual((workflow.runtime/'share/notices/source-license.txt').read_text(), 'source')
        self.assertEqual((workflow.runtime/'xdzip-update-helper.exe').read_bytes(), b'updater fixture')
        self.assertEqual((workflow.runtime/'xdzip-native-codec.exe').read_bytes(), b'codec fixture')
        self.assertEqual((workflow.runtime/'xdzip-image-preview.exe').read_bytes(), b'image worker fixture')
        self.assertEqual((workflow.runtime/'xdzip-association.exe').read_bytes(), b'association fixture')
        self.assertEqual((workflow.runtime/'xdzip-shell.dll').read_bytes(), b'shell extension fixture')
        for icon_id in WINDOWS_ICONS.values():
            self.assertEqual((workflow.runtime/f'xdzip-{icon_id}.ico').read_bytes(), b'fixture icon')
        self.assertEqual((workflow.runtime/'share/notices/Microsoft-VC-runtime/LICENSE.txt').read_text(), 'CRT notice')
        self.assertFalse((notices/'Windows-SDK-graphics').exists())
        for relative in ['Microsoft-VC-runtime/LICENSE.txt', 'Windows-runtime-NOTICE.txt']:
            self.assertEqual((notices/relative).read_bytes(), (workflow.runtime/'share/notices'/relative).read_bytes())

    def test_test_is_offscreen_and_never_implicitly_builds_or_installs(self):
        workflow = self.workflow('linux')
        self.receipt(workflow)
        with patch.object(workflow, 'source', return_value=self.source), \
                patch.object(workflow, 'doctor'), patch.object(workflow, 'run') as run:
            result = workflow.test()
        commands = [call.args[0] for call in run.call_args_list]
        self.assertIn(['cargo', 'test', '--workspace', '--locked'], commands)
        self.assertTrue(any(command[0] == 'ctest' for command in commands))
        self.assertTrue(all('--no-tests=error' in command for command in commands if command[0] == 'ctest'))
        self.assertFalse(any('--build' in command or 'install-qt' in command for command in commands))
        self.assertTrue(all(call.kwargs['env']['QT_QPA_PLATFORM'] == 'offscreen' for call in run.call_args_list))
        self.assertNotIn('QT_QPA_PLATFORM', workflow.env)
        self.assertIn('separate', result['rendering'])
        self.assertEqual(result['rust_workspace'], 'passed')

    def test_skipped_rust_is_not_reported_as_executed_elsewhere(self):
        workflow = self.workflow('linux')
        workflow.args.skip_rust = True
        self.receipt(workflow)
        with patch.object(workflow, 'source', return_value=self.source), \
                patch.object(workflow, 'doctor'), patch.object(workflow, 'run') as run:
            result = workflow.test()
        self.assertEqual(result['rust_workspace'], 'not-run')
        self.assertFalse(any(call.args[0][0] == 'cargo' for call in run.call_args_list))
        self.assertTrue(any(call.args[0][0] == 'ctest' for call in run.call_args_list))

    def test_subscripts_use_the_selected_python_and_same_environment(self):
        workflow = self.workflow('windows')
        workflow.tools_python.parent.mkdir(parents=True)
        workflow.tools_python.write_bytes(b'python fixture')
        workflow = self.workflow('windows')
        with patch.object(desktop.subprocess, 'run', return_value=subprocess.CompletedProcess([], 0, 'ok')) as run, \
                contextlib.redirect_stdout(io.StringIO()):
            workflow.script('collect-notices.py', workflow.output/'notices')
        command = run.call_args.args[0]
        self.assertEqual(command[0], str(workflow.tools_python))
        self.assertEqual(command[1], str(self.root/'scripts/collect-notices.py'))
        self.assertIs(run.call_args.kwargs['env'], workflow.env)

    def test_verify_rejects_modified_or_escaped_artifacts(self):
        workflow = self.workflow()
        workflow.output.mkdir(parents=True)
        artifact = workflow.output/'package.dmg'
        artifact.write_bytes(b'owned package')
        items = workflow.hashes([artifact])
        workflow.verify_hashes(items)
        artifact.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'changed or is missing'):
            workflow.verify_hashes(items)
        with self.assertRaisesRegex(ValueError, 'changed or is missing'):
            workflow.verify_hashes([{'file': '../outside', 'sha256': 'a'*64}])

    def test_msix_verify_checks_manifest_and_unsigned_menu_policy(self):
        package = self.root/'test.msix'
        template = ('<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10">'
                    '<Identity Name="xdzip.Test" Publisher="CN=test" Version="1.0.27.0" '
                    'ProcessorArchitecture="x64"/><Properties>'
                    '<PublisherDisplayName>Test Publisher</PublisherDisplayName>'
                    '</Properties><Resources><Resource Language="en-US"/>'
                    '<Resource Language="zh-CN"/></Resources>{}</Package>')
        def write_manifest(extra='', signature=False):
            with zipfile.ZipFile(package, 'w') as archive:
                archive.writestr('AppxManifest.xml', template.format(extra))
                if signature:
                    archive.writestr('AppxSignature.p7x', b'fixture')
        report = {'name': 'xdzip.Test', 'publisher': 'CN=test', 'version': '1.0.27.0',
                  'publisher_display_name': 'Test Publisher', 'languages': ['en-US', 'zh-CN']}
        write_manifest()
        desktop.verify_msix_identity(package, report)
        desktop.verify_msix_identity(package, {key: value for key, value in report.items() if key != 'languages'})
        with self.assertRaisesRegex(ValueError, 'identity'):
            desktop.verify_msix_identity(package, {**report, 'languages': ['en-US']})
        with self.assertRaisesRegex(ValueError, 'identity'):
            desktop.verify_msix_identity(package, {**report, 'name': 'wrong'})
        with self.assertRaisesRegex(ValueError, 'identity'):
            desktop.verify_msix_identity(package, {**report, 'publisher_display_name': 'wrong'})
        with self.assertRaisesRegex(ValueError, 'identity'):
            desktop.verify_msix_identity(package, {**report, 'publisher_display_name': None})
        write_manifest('<Extension Category="windows.fileExplorerContextMenus"/>')
        with self.assertRaisesRegex(ValueError, 'context menu'):
            desktop.verify_msix_identity(package, report)
        write_manifest(signature=True)
        with self.assertRaisesRegex(ValueError, 'signature'):
            desktop.verify_msix_identity(package, report)

    def test_store_and_sideload_shell_policy_is_verified_from_package(self):
        import importlib.util
        spec = importlib.util.spec_from_file_location('msix_builder', Path(__file__).with_name('build-windows-msix.py'))
        builder = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(builder)
        package = self.root/'channels.msix'
        for channel in ('store', 'sideload'):
            shell_library = 'shell/xdzip-shell-' + 'a'*16 + '.dll'
            report = {'name': 'xdzip.Test', 'publisher': 'CN=test', 'version': '1.0.27.0',
                      'publisher_display_name': 'xdzip', 'channel': channel, 'classic_context_menu': channel == 'sideload',
                      'modern_context_menu_declaration': channel == 'store', 'shell_library': shell_library}
            with zipfile.ZipFile(package, 'w') as output:
                output.writestr('AppxManifest.xml', builder.manifest('xdzip.Test', 'CN=test', 27, 'xdzip', channel, shell_library))
                output.writestr(shell_library, b'owned fixture')
                output.writestr('xdzip-msix-channel.txt', builder.marker(channel))
            desktop.verify_msix_identity(package, report)
            with self.assertRaises(ValueError):
                desktop.verify_msix_identity(package, {**report, 'channel': 'sideload' if channel == 'store' else 'store'})

    def test_verify_does_not_require_current_checkout_to_match_package(self):
        workflow = self.workflow()
        workflow.output.mkdir(parents=True)
        dmg = workflow.output/'package.dmg'
        dmg.write_bytes(b'old verified package')
        report = {'status': 'passed', 'platform': 'macos', 'artifacts': workflow.hashes([dmg])}
        (workflow.output/'package.json').write_text(json.dumps(report))
        with patch.object(workflow, 'doctor'), patch.object(workflow, 'script') as script, \
                patch.object(workflow, 'source', side_effect=AssertionError('Verify must bind package, not checkout')):
            result = workflow.verify()
        self.assertEqual(result['deployment'], 'passed')
        self.assertEqual(script.call_args_list[0].args[0], 'verify-macos-dmg.py')

    def test_installer_does_not_implicitly_redeploy_runtime(self):
        workflow = self.workflow('linux')
        with patch.object(workflow, 'script') as script:
            with self.assertRaisesRegex(ValueError, 'kind runtime'):
                workflow.installer_package()
            script.assert_not_called()

    def test_repeated_windows_verification_preserves_previous_harness(self):
        workflow = self.workflow('windows')
        workflow.args.kind = 'runtime'
        workflow.output.mkdir(parents=True)
        for required in (workflow.tests, workflow.qt/'bin/Qt6Test.dll', workflow.qt/'bin/Qt6QuickTest.dll',
                         workflow.qt/'plugins/platforms/qoffscreen.dll'):
            required.parent.mkdir(parents=True, exist_ok=True)
            required.write_bytes(b'fixture')
        previous = workflow.output/'windows-runtime-test'
        previous.mkdir()
        evidence = previous/'result.json'
        evidence.write_text('previous evidence')
        with patch.object(workflow, 'doctor'), patch.object(workflow, 'runtime_receipt', return_value={'source': self.source}), \
                patch.object(workflow, 'script') as script:
            workflow.verify()
            workflow.verify()
        calls = [call.args for call in script.call_args_list if call.args[0] == 'verify_windows_runtime.py']
        directories = [args[args.index('--output')+1] for args in calls]
        self.assertEqual(len(set(directories)), 2)
        self.assertTrue(all(path.parent == workflow.output and not path.exists() for path in directories))
        self.assertEqual(evidence.read_text(), 'previous evidence')

    def test_windows_verification_rejects_missing_quick_test_library(self):
        workflow = self.workflow('windows')
        workflow.args.kind = 'runtime'
        for required in (workflow.tests, workflow.qt/'bin/Qt6Test.dll',
                         workflow.qt/'plugins/platforms/qoffscreen.dll'):
            required.parent.mkdir(parents=True, exist_ok=True)
            required.write_bytes(b'fixture')
        with patch.object(workflow, 'doctor'), patch.object(workflow, 'runtime_receipt', return_value={'source': self.source}), \
                patch.object(workflow, 'script') as script:
            with self.assertRaisesRegex(ValueError, 'Quick Test'):
                workflow.verify()
            script.assert_not_called()

    def test_all_verification_rejects_receipt_from_another_platform(self):
        workflow = self.workflow('linux')
        workflow.output.mkdir(parents=True)
        fixture = workflow.build/'apps/desktop/m2-flat.zip'
        fixture.parent.mkdir(parents=True)
        fixture.write_bytes(b'owned zip fixture')
        (workflow.output/'package-installer.json').write_text(json.dumps({
            'status': 'passed', 'source': self.source, 'platform': 'windows', 'artifacts': []}))
        with patch.object(workflow, 'doctor'), patch.object(workflow, 'runtime_receipt', return_value={'source': self.source}), \
                patch.object(workflow, 'script') as script:
            with self.assertRaisesRegex(ValueError, 'identities differ'):
                workflow.verify()
            script.assert_not_called()

    def test_source_fingerprint_includes_changed_untracked_bytes(self):
        subprocess.run(['git', 'init', '-q', self.root], check=True)
        subprocess.run(['git', '-C', self.root, '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid',
                        'commit', '-q', '--allow-empty', '-m', 'fixture'], check=True)
        source = self.root/'new-source.txt'
        source.write_text('first')
        workflow = self.workflow('linux')
        first = workflow.source()
        source.write_text('other')
        second = workflow.source()
        self.assertTrue(first['dirty'])
        self.assertEqual(first['revision'], second['revision'])
        self.assertNotEqual(first['fingerprint'], second['fingerprint'])


if __name__ == '__main__':
    unittest.main()
