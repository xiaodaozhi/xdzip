# scripts/test-release-protocol.py

import copy
from contextlib import redirect_stdout
import importlib.util
import io
import json
import os
from pathlib import Path
import plistlib
import re
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import tarfile
import tomllib
import unittest
from unittest.mock import Mock, patch
import release_handoff as handoff
from release_protocol import TARGETS, create, reject_corresponding_source_archives, select, validate
from release_evidence import compare_macho_sections, macho_sections, verify_bindings

SPEC = importlib.util.spec_from_file_location('publish_release', Path(__file__).with_name('publish-release.py'))
PUBLISH = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PUBLISH)
PREPARE_SPEC = importlib.util.spec_from_file_location('prepare_release', Path(__file__).with_name('prepare-release.py'))
PREPARE = importlib.util.module_from_spec(PREPARE_SPEC)
PREPARE_SPEC.loader.exec_module(PREPARE)


class IntelManifestTests(unittest.TestCase):
    def test_separate_intel_manifests_preserve_legacy_and_reject_crossed_feeds(self):
        import release_protocol as protocol
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            version = {'display_version': '1.0.0', 'channel': 'stable', 'build': 1}
            for targets, prefix in ((protocol.TARGETS, 'xdzip'), (protocol.INTEL_TARGETS, 'xdzip'),
                                    (protocol.CLI_TARGETS, 'xdzip-cli'), (protocol.INTEL_CLI_TARGETS, 'xdzip-cli')):
                for suffix, _ in targets.values():
                    (directory / f'{prefix}-1.0.0-{suffix}').write_bytes(b'fixture')
            arm = protocol.create(directory, version, 'xiaodaozhi/xdzip', 'a' * 40)
            intel = protocol.create(directory, version, 'xiaodaozhi/xdzip', 'a' * 40, intel=True)
            cli = protocol.create_cli(directory, version, 'xiaodaozhi/xdzip', 'a' * 40, intel=True)
            protocol.validate(arm, directory)
            protocol.validate(intel, directory, intel=True)
            protocol.validate_cli(cli, directory, intel=True)
            with self.assertRaises(ValueError):
                protocol.validate(intel, directory)
            intel['macos_appcast_url'] = 'https://github.com/xiaodaozhi/xdzip/releases/download/v1.0.0/appcast.xml'
            with self.assertRaises(ValueError):
                protocol.validate(intel, directory, intel=True)


class SingleRunReleaseWorkflowTests(unittest.TestCase):
    def test_release_workflow_has_one_manual_entry_and_reuses_native_artifacts(self):
        workflow = (Path(__file__).resolve().parents[1] / '.github/workflows/release.yml').read_text(encoding='utf-8')
        self.assertNotIn('  push:', workflow)
        self.assertNotIn('validate_only', workflow)
        self.assertEqual(workflow.count('      - name: Assemble complete immutable release\n'), 1)
        self.assertIn('environment: release-signing', workflow)
        self.assertIn('python3 scripts/prepare-release.py --packages build/packages --output build/assembled --repository "$GITHUB_REPOSITORY" --require-update-signature', workflow)
        self.assertIn('publication=--defer-public-check', workflow)
        self.assertIn(' --verify-public', workflow)

    def test_store_package_uses_verified_windows_handoff_outside_public_assets(self):
        workflow = (Path(__file__).resolve().parents[1] / '.github/workflows/release.yml').read_text(encoding='utf-8')
        store = workflow.split('\n  store-msix:\n', 1)[1].split('\n  native-sessions:\n', 1)[0]
        publish = workflow.split('\n  publish:\n', 1)[1].split('\n  verify-public:\n', 1)[0]
        self.assertIn('needs: [resolve, native, native-arm, native-intel, native-linux, verify, verify-arm, verify-intel, verify-linux]', store)
        self.assertIn("${{ needs.native.outputs.package_id || '0' }}", store)
        self.assertIn('python scripts/package-store-release-handoff.py', store)
        self.assertIn('build/review/xdzip-windows-x64.msix', store)
        self.assertNotIn('windows-store-msix-', publish)
        self.assertNotIn('.msix', publish)

    def test_store_handoff_rejects_bad_input_before_packaging(self):
        spec = importlib.util.spec_from_file_location('store_handoff', Path(__file__).with_name('package-store-release-handoff.py'))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        env = {'RUNNER_OS': 'Windows', 'RUNNER_ARCH': 'X64', 'XDZIP_STORE_MSIX_NAME': 'example',
               'XDZIP_STORE_MSIX_PUBLISHER': 'CN=example', 'XDZIP_STORE_MSIX_PUBLISHER_DISPLAY_NAME': 'example'}
        with patch.dict(os.environ, env, clear=True), patch.object(module.release_handoff, 'unpack', side_effect=ValueError('bad handoff')), patch.object(module.desktop, 'Workflow') as workflow:
            with self.assertRaisesRegex(ValueError, 'bad handoff'):
                module.main()
            workflow.assert_not_called()

    def test_store_handoff_packages_and_verifies_from_runtime(self):
        spec = importlib.util.spec_from_file_location('store_handoff_valid', Path(__file__).with_name('package-store-release-handoff.py'))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        env = {'RUNNER_OS': 'Windows', 'RUNNER_ARCH': 'X64', 'XDZIP_STORE_MSIX_NAME': 'example',
               'XDZIP_STORE_MSIX_PUBLISHER': 'CN=example', 'XDZIP_STORE_MSIX_PUBLISHER_DISPLAY_NAME': 'example'}
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            (output/'windows-msix.json').write_text(json.dumps({'channel':'store','signed':False,'version':'1.0.1.0','sha256':'a'*64}))
            instance = Mock(output=output)
            with patch.dict(os.environ, env, clear=True), patch.object(module.release_handoff, 'unpack') as unpack, patch.object(module.desktop, 'Workflow', return_value=instance):
                module.main()
                unpack.assert_called_once_with('windows')
                instance.msix_package.assert_called_once_with()
                instance.verify.assert_called_once_with()
                self.assertEqual([call.args[0] for call in instance.save.call_args_list], ['package-msix', 'store-msix-verify'])

    def test_release_workflow_does_not_build_or_upload_corresponding_source_archives(self):
        workflow = (Path(__file__).resolve().parents[1] / '.github/workflows/release.yml').read_text(encoding='utf-8')
        self.assertNotIn('prepare-source-delivery.py', workflow)
        self.assertNotIn('corresponding-source.tar.gz', workflow)
        self.assertNotIn('release-source', workflow)
        self.assertIn('needs: [resolve, windows-x86, native, native-arm, native-intel, native-linux, verify, verify-arm, verify-intel, verify-linux, native-sessions, native-sessions-arm, native-sessions-intel, native-sessions-linux, contracts]', workflow)
        self.assertGreaterEqual(workflow.count('--notes-file "release-policy/release-notes/'), 2)
        self.assertIn('path: release-policy', workflow)


class NativeHandoffTests(unittest.TestCase):
    def staged_cli(self, build):
        inputs = build/'release-cli'
        (inputs/'payload/bin').mkdir(parents=True)
        (inputs/'payload/bin/xdzip').write_bytes(b'owned fixture')
        (inputs/'verification.json').write_text('{}')

    def test_schema_binds_frozen_checkout_and_inputs(self):
        env = dict(GITHUB_ACTIONS='true', GITHUB_REPOSITORY='owner/repo', GITHUB_RUN_ID='123')
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, env), \
                patch.object(handoff.subprocess, 'check_output', side_effect=lambda cmd, **kw:
                             'a' * 40 if cmd[1] == 'rev-parse' else ''):
            directory = Path(temp)
            actual = handoff.identity('linux')
            self.assertEqual(actual['schema_version'], 3)
            self.assertEqual(actual['version'], json.loads((handoff.ROOT / 'VERSION.json').read_bytes()))
            for key in ('version', 'revision', 'run_id', 'repository', 'rust_channel', 'license_pins_sha256',
                        'platform', 'architecture', 'schema_version'):
                with self.subTest(key=key):
                    handoff.write_receipt(directory, {**actual, key: 'wrong'})
                    with self.assertRaises(ValueError):
                        handoff.read_receipt(directory, 'linux')


    def test_handoff_carries_the_runtime_license_texts_separately_from_notices(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            build = root/'build'
            review = build/'review'
            packages = build/'release-package'
            work = build/'release-handoff'
            for directory in (packages/'notices', packages/'runtime-notices/license-texts',
                              review/'sbom-schemas'):
                directory.mkdir(parents=True)
            (packages/'package.json').write_text('{}', encoding='utf-8')
            self.staged_cli(build)
            text = packages/'runtime-notices/license-texts/owned.txt'
            text.write_bytes(b'owned runtime license')
            with patch.dict(os.environ, RUNNER_ARCH='ARM64'), patch.multiple(
                    handoff, ROOT=root, BUILD=build, REVIEW=review, HANDOFF=work), patch.object(
                    handoff, 'identity', return_value={}):
                handoff.pack('macos')
            with tarfile.open(work/handoff.ARCHIVE, 'r:gz') as archive:
                with archive.extractfile(text.relative_to(root).as_posix()) as saved:
                    self.assertEqual(saved.read(), text.read_bytes())

    def test_intel_handoff_requires_matching_runner_architecture(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            build, review, work = root/'build', root/'build/review', root/'build/release-handoff'
            packages = build/'release-package'
            for directory in (packages/'notices', packages/'runtime-notices', review/'sbom-schemas'):
                directory.mkdir(parents=True)
            (packages/'package.json').write_text('{}')
            self.staged_cli(build)
            with patch.multiple(handoff, ROOT=root, BUILD=build, REVIEW=review, HANDOFF=work), \
                    patch.object(handoff, 'identity', return_value={}):
                with patch.dict(os.environ, RUNNER_ARCH='ARM64'):
                    with self.assertRaisesRegex(ValueError, 'expected native architecture'):
                        handoff.pack('macos-intel')
                with patch.dict(os.environ, RUNNER_ARCH='X64'):
                    handoff.pack('macos-intel')
                self.assertTrue((work/handoff.ARCHIVE).is_file())

    def test_developer_rank_fixture_leaves_the_distribution_bundle_unchanged(self):
        spec = importlib.util.spec_from_file_location('registration', Path(__file__).with_name('check-macos-registration.py'))
        registration = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(registration)
        with tempfile.TemporaryDirectory() as temporary:
            build = Path(temporary)
            app = build/'xdzip.app'
            exe = app/'Contents/MacOS/xdzip'
            exe.parent.mkdir(parents=True)
            exe.write_bytes(b'owned executable')
            plist = app/'Contents/Info.plist'
            original = plistlib.dumps({'CFBundleDocumentTypes': [{'LSHandlerRank': 'Alternate'}]})
            plist.write_bytes(original)
            with registration.registration_target(app, True, build) as fixture:
                ranks = plistlib.loads((fixture/'Contents/Info.plist').read_bytes())
                self.assertEqual(ranks['CFBundleDocumentTypes'][0]['LSHandlerRank'], 'None')
                self.assertEqual((fixture/'Contents/MacOS/xdzip').read_bytes(), exe.read_bytes())
                self.assertEqual(plist.read_bytes(), original)
            self.assertFalse(fixture.exists())

    def test_retry_can_restore_the_same_bytes_and_rejects_the_wrong_run_or_modified_archive(self):
        self.enterContext(patch.dict(os.environ, GITHUB_RUN_ATTEMPT='2'))
        identity = {'schema_version': 3, 'repository': 'owner/repo', 'run_id': '5',
                    'producer': dict(attempt=1, qt='6.8.2', qmake_sha256='d'*64,
                                     cmake_cache_sha256='e'*64, desktop_build_sha256='f'*64),
                    'revision': 'a' * 40, 'platform': 'linux'}
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            build = root/'build'
            work = build/'release-handoff'
            work.mkdir(parents=True)
            archive = work/handoff.ARCHIVE
            with tarfile.open(archive, 'w:gz') as writer:
                member = tarfile.TarInfo('build/review/linux/bin/xdzip')
                member.size = len(b'owned candidate')
                member.mode = 0o755
                writer.addfile(member, io.BytesIO(b'owned candidate'))
            handoff.write_receipt(work, {**identity, 'archive_sha256': handoff.sha256(archive)})
            os.environ['XDZIP_HANDOFF_SHA256'] = handoff.sha256(work/'receipt.json')
            with patch.dict(os.environ, RUNNER_ARCH='X64'), patch.multiple(
                    handoff, ROOT=root, BUILD=build, HANDOFF=work), patch.object(
                    handoff, 'identity', return_value={**identity, 'run_id': '6'}):
                with self.assertRaisesRegex(ValueError, 'different run'):
                    handoff.unpack('linux')
            with patch.dict(os.environ, RUNNER_ARCH='X64'), patch.multiple(
                    handoff, ROOT=root, BUILD=build, HANDOFF=work), patch.object(
                    handoff, 'identity', return_value=identity):
                handoff.unpack('linux')
                self.assertEqual((build/'review/linux/bin/xdzip').read_bytes(), b'owned candidate')
                with self.assertRaisesRegex(ValueError, 'occupied'):
                    handoff.unpack('linux')
                with archive.open('ab') as stream:
                    stream.write(b'tampered')
                with self.assertRaisesRegex(ValueError, 'checksum mismatch'):
                    handoff.unpack('linux')
                with tarfile.open(archive, 'w:gz') as writer:
                    link = tarfile.TarInfo('build/review/owned-link')
                    link.type = tarfile.SYMTYPE
                    link.linkname = 'owned-target'
                    writer.addfile(link)
                handoff.write_receipt(work, {**identity, 'archive_sha256': handoff.sha256(archive)})
                with self.assertRaisesRegex(ValueError, 'receipt digest'):
                    handoff.unpack('linux')
                os.environ['XDZIP_HANDOFF_SHA256'] = handoff.sha256(work/'receipt.json')
                with self.assertRaisesRegex(ValueError, 'Invalid or occupied'):
                    handoff.unpack('linux')


class ProductionUpdateWorkflowTests(unittest.TestCase):
    def assert_macos_toolchain_prepared(self, workflow, channel, components):
        macos = workflow.split('\n  macos:\n', 1)[1].split('\n  linux:\n', 1)[0]
        preparation = macos.split('      - name: Prepare native Apple Silicon SDK', 1)[1].split('\n      - name:', 1)[0]
        commands = [line.strip() for line in preparation.splitlines()
                    if line.strip().startswith('rustup toolchain install ')]
        self.assertEqual(len(commands), 1)
        args = shlex.split(commands[0])
        self.assertEqual(args[:4], ['rustup', 'toolchain', 'install', channel])
        self.assertEqual({args[i + 1] for i, arg in enumerate(args[:-1]) if arg == '--component'}, components)
        self.assertNotIn('secrets.', preparation)

    def test_macos_prepares_declared_components_before_secret_free_admission(self):
        root = Path(__file__).resolve().parents[1]
        toolchain = tomllib.loads((root / 'rust-toolchain.toml').read_text(encoding='utf-8'))['toolchain']
        path = root / '.github/workflows/update-regression.yml'
        workflow = path.read_text(encoding='utf-8')
        self.assert_macos_toolchain_prepared(workflow, toolchain['channel'], set(toolchain['components']))
        macos = workflow.split('\n  macos:\n', 1)[1].split('\n  macos_intel:\n', 1)[0]
        step = 'Check production-signing admission with test keys only'
        admission = macos.split(f'      - name: {step}\n', 1)[1].split('\n      - name:', 1)[0]
        self.assertIn('python3 scripts/test-production-update-signing.py', admission)
        self.assertNotIn('secrets.', admission)
        self.assertLess(macos.index('Prepare native Apple Silicon SDK'), macos.index(step))


@patch.dict(os.environ, {'XDZIP_MACOS_INTEL_CI': '0'})
class MacReleaseEvidenceTests(unittest.TestCase):
    @staticmethod
    def image(code=b'owned code', signature=b'first signature', zero_bytes=16,
              uuid=b'0123456789abcdef', import_version=0x10000):
        commands = []
        for segment, section, length, offset, flags in [
            (b'__TEXT', b'__text', len(code), 512, 0),
            (b'__DATA', b'__bss', zero_bytes, 0, 1),
        ]:
            command = struct.pack('<II16sQQQQiiII', 0x19, 152, segment, 0x100000000,
                                  4096, 0, len(code), 7, 5, 1, 0)
            command += struct.pack('<16s16sQQIIIIIIII', section, segment, 0x100000200,
                                   length, offset, 0, 0, 0, flags, 0, 0, 0)
            commands.append(command)
        commands.append(struct.pack('<II16s', 0x1B, 24, uuid))
        name = b'@rpath/QtCore.framework/Versions/A/QtCore\0'
        import_size = (24 + len(name) + 7) & ~7
        commands.append((struct.pack('<6I', 0xC, import_size, 24, 0, import_version, 0x10000) + name).ljust(import_size, b'\0'))
        commands.append(struct.pack('<4I', 0x1D, 16, 512 + len(code), len(signature)))
        table = b''.join(commands)
        header = struct.pack('<8I', 0xFEEDFACF, 0x0100000C, 0, 2, len(commands), len(table), 0, 0)
        return (header + table).ljust(512, b'\0') + code + signature

    def test_signature_metadata_changes_preserve_exact_section_relation(self):
        before, after = self.image(), self.image(signature=b'replacement ad-hoc signature')
        proof = compare_macho_sections(before, after)
        self.assertNotEqual(proof['compiled_sha256'], proof['deployed_sha256'])
        self.assertEqual(proof['status'], 'exact-code-data-section-match')
        self.assertEqual(len(proof['sections']), 2)

    def test_changed_code_and_zero_fill_size_are_rejected(self):
        for changed in [self.image(code=b'changed code'), self.image(zero_bytes=17)]:
            with self.subTest(changed=changed[-20:]):
                with self.assertRaisesRegex(ValueError, 'changed compiled'):
                    compare_macho_sections(self.image(), changed)

    def test_changed_uuid_and_import_versions_are_rejected(self):
        for changed in [self.image(uuid=b'fedcba9876543210'), self.image(import_version=0x20000)]:
            with self.subTest(changed=changed[-20:]):
                with self.assertRaises(ValueError):
                    compare_macho_sections(self.image(), changed)

    def test_truncated_commands_and_section_data_are_rejected(self):
        data = self.image()
        truncated_command = bytearray(data)
        struct.pack_into('<I', truncated_command, 20, len(data) + 1)
        escaped_section = bytearray(data)
        struct.pack_into('<Q', escaped_section, 32 + 72 + 40, len(data) + 1)
        bad_size = bytearray(data)
        struct.pack_into('<I', bad_size, 36, 7)
        for bad in [data[:30], truncated_command, escaped_section, bad_size]:
            with self.subTest(length=len(bad)):
                with self.assertRaises(ValueError):
                    macho_sections(bad)

    def test_architecture_and_duplicate_sections_are_rejected(self):
        foreign = bytearray(self.image())
        struct.pack_into('<I', foreign, 4, 0x01000007)
        with self.assertRaisesRegex(ValueError, 'arm64'):
            macho_sections(foreign)
        duplicate = bytearray(self.image())
        duplicate[32 + 152:32 + 304] = duplicate[32:32 + 152]
        with self.assertRaisesRegex(ValueError, 'Duplicate'):
            macho_sections(duplicate)

    def bindings(self):
        revision = 'a' * 40
        identity = {'revision': revision[:12], 'dirty': False}
        match = compare_macho_sections(self.image(), self.image(signature=b'new signature'))
        audit = {'status': 'passed', 'mode': 'deployed', 'platform': 'macos', 'identity': identity,
                 'app': 'Contents/MacOS/xdzip',
                 'files': [{'path': 'Contents/MacOS/xdzip', 'sha256': match['deployed_sha256']}]}
        resource = {'identity': dict(identity), 'app_sha256': match['deployed_sha256']}
        link = {'app_sha256': match['compiled_sha256']}
        sdk = {'revision': revision, 'source_dirty': False}
        return [revision, audit, resource, link, sdk, match]

    def test_distinct_compiled_and_deployed_images_bind_to_their_own_proof(self):
        verify_bindings(*self.bindings())

    def test_mixed_resource_link_and_sdk_proofs_are_rejected(self):
        for index, field, value in [(2, 'app_sha256', '0' * 64),
                                    (3, 'app_sha256', '0' * 64),
                                    (4, 'revision', 'b' * 40),
                                    (4, 'source_dirty', True),
                                    (5, 'deployed_sha256', '0' * 64),
                                    (5, 'comparison', 'unverified'),
                                    (5, 'fingerprint', None)]:
            values = self.bindings()
            values[index][field] = value
            with self.subTest(proof=index, field=field):
                with self.assertRaises(ValueError):
                    verify_bindings(*values)
        values = self.bindings()
        values[2]['identity']['dirty'] = True
        with self.assertRaises(ValueError):
            verify_bindings(*values)


class MaterialsTests(unittest.TestCase):
    def test_referenced_license_texts_are_delivered_and_tampering_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp)/'source'; (source/'notices').mkdir(parents=True)
            text = source/'runtime-notices/license-texts/owned.txt'
            text.parent.mkdir(parents=True); text.write_bytes(b'owned license')
            report = {'license_materials_base': 'runtime-notices',
                      'license_materials': {'owned': {'file': 'license-texts/owned.txt', 'sha256': PREPARE.sha256(text)}}}
            (source/'runtime-attribution.json').write_text(json.dumps(report))
            output = Path(temp)/'materials.tar.gz'
            PREPARE.materials_archive(source, output)
            with tarfile.open(output) as archive:
                self.assertEqual(archive.extractfile('runtime-notices/license-texts/owned.txt').read(), b'owned license')
            text.write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'missing or changed'):
                PREPARE.materials_archive(source, output)
            report['license_materials_base'] = '../outside'
            (source/'runtime-attribution.json').write_text(json.dumps(report))
            with self.assertRaisesRegex(ValueError, 'Unbounded'):
                PREPARE.materials_archive(source, output)


class ReleaseProtocolTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        for suffix, _ in TARGETS.values():
            (self.directory/('xdzip-0.1.0-alpha.1-'+suffix)).write_bytes(b'owned package fixture')
        self.manifest = create(self.directory, dict(display_version='0.1.0-alpha.1', channel='alpha', build=14), 'owner/repo', 'a'*40)

    def test_channel_and_semantic_version_selection(self):
        args = ('windows', 'x86_64', 'zip')
        self.assertIsNotNone(select(self.manifest, '0.0.9', ['alpha'], *args))
        self.assertIsNone(select(self.manifest, '0.1.0-alpha.1', ['alpha'], *args))
        self.assertIsNone(select(self.manifest, '0.1.0', ['alpha'], *args))
        self.assertIsNone(select(self.manifest, '0.0.9', ['stable'], *args))
        self.assertIsNone(select(self.manifest, '0.0.9', ['alpha'], 'windows', 'arm64', 'zip'))

    def test_missing_package_and_mutated_hash_fail_closed(self):
        invalid = copy.deepcopy(self.manifest)
        invalid['assets'].pop()
        with self.assertRaises(ValueError): validate(invalid)
        invalid = copy.deepcopy(self.manifest)
        invalid['assets'][0]['url'] = invalid['assets'][0]['url'].replace('/v0.1.0-alpha.1/', '/latest/')
        with self.assertRaises(ValueError): validate(invalid)
        asset = self.directory/self.manifest['assets'][0]['filename']
        asset.write_bytes(b'tampered')
        with self.assertRaises(ValueError): validate(self.manifest, self.directory)

    def test_corresponding_source_archives_are_rejected_from_release_directories(self):
        archive = self.directory/'xdzip-0.1.0-alpha.1-corresponding-source.tar.gz'
        archive.write_bytes(b'large source package')
        with self.assertRaisesRegex(ValueError, 'not accepted as release assets'):
            validate(self.manifest, self.directory)
        archive.unlink()
        with self.assertRaisesRegex(ValueError, 'not accepted as release assets'):
            reject_corresponding_source_archives([self.directory/'renamed-corresponding-source.zip'])


class ReleaseNotesTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.version = dict(display_version='0.1.0-alpha.7', channel='alpha', build=20)
        self.notes = self.root/'reviewed.md'
        self.body = '# xdzip 0.1.0-alpha.7\n\nWindows 人工验收通过，macOS 未执行。\n\nWindows accepted; macOS not performed.\n'
        self.notes.write_text('<!-- xdzip-release {"version":"0.1.0-alpha.7","build":20} -->\n\n'+self.body,
                              encoding='utf-8')
        self.commands = []
        self.draft = dict(tagName='v0.1.0-alpha.7', isDraft=True, isPrerelease=True,
                          assets=[], body=self.body)

    def invoke(self, *arguments, state=None, source=None, use_override=True,
               created_state=None, public_state=None, state_after_public_download=None):
        current = copy.deepcopy(state)
        downloads = 0
        def command(args, **kwargs):
            nonlocal current, downloads
            self.commands.append(args)
            if args[:3] == ['gh', 'release', 'view']:
                return subprocess.CompletedProcess(args, 1 if current is None else 0,
                    '' if current is None else json.dumps(current))
            if args[:3] == ['gh', 'release', 'list']:
                releases = [] if current is None else [dict(
                    tagName=current['tagName'], isLatest=True, isPrerelease=current['isPrerelease'])]
                return subprocess.CompletedProcess(args, 0, json.dumps(releases))
            if args[:3] == ['gh', 'release', 'create']:
                current = copy.deepcopy(self.draft if created_state is None else created_state)
            if args[:3] == ['gh', 'release', 'edit']:
                current = copy.deepcopy(public_state if public_state is not None else
                                        dict(self.draft, isDraft=False))
            if args[:3] == ['gh', 'release', 'download']:
                downloads += 1
                shutil.copytree(source, Path(args[args.index('--dir')+1]), dirs_exist_ok=True)
                if downloads == 2 and state_after_public_download is not None:
                    current = copy.deepcopy(state_after_public_download)
            return subprocess.CompletedProcess(args, 0, '')
        with patch.object(PUBLISH, 'ROOT', self.root), patch.object(PUBLISH.runpy, 'run_path',
                return_value={'version_info': lambda: self.version}), patch.object(PUBLISH.subprocess, 'run', side_effect=command), \
                patch.object(sys, 'argv', ['publish-release.py', *(['--notes-file', str(self.notes)] if use_override else []), *arguments]), \
                patch('release_updates.verify_release_updates'), patch('release_updates.verify_cli_updates'), \
                redirect_stdout(io.StringIO()):
            PUBLISH.main()

    def test_offline_preflight_and_default_version_file_preserve_reviewed_acceptance(self):
        path = self.root/'release-notes/0.1.0-alpha.7.md'
        path.parent.mkdir()
        path.write_bytes(self.notes.read_bytes())
        self.invoke('--check-notes', use_override=False)
        self.assertEqual(self.commands, [])
        self.assertEqual(PUBLISH.load_notes(path, self.version), self.body)
        self.assertNotIn('首个', self.body)

    def test_development_channel_cannot_be_published(self):
        self.version = dict(display_version='0.1.0-dev.23', channel='development', build=23)
        with self.assertRaisesRegex(ValueError, 'Development channel'):
            self.invoke('--check-notes')
        self.assertEqual(self.commands, [])

    def test_new_version_without_notes_cannot_reuse_previous_acceptance(self):
        with self.assertRaises(FileNotFoundError): self.invoke('--check-notes', use_override=False)
        self.assertEqual(self.commands, [])

    def test_gh_captures_multilingual_output_without_changing_characters(self):
        original_run = subprocess.run
        message = '已验收，仍待审查'
        def utf8_output(args, **kwargs):
            code = 'import sys;sys.stdout.buffer.write('+repr(message.encode('utf-8'))+')'
            return original_run([sys.executable, '-c', code], **kwargs)
        with patch.object(PUBLISH.subprocess, 'run', side_effect=utf8_output):
            self.assertEqual(PUBLISH.gh('test-output', capture=True), message)

    def test_mismatched_version_build_and_unreviewed_notes_fail_before_github(self):
        valid = self.notes.read_text(encoding='utf-8')
        for invalid in [valid.replace('"build":20', '"build":19'), valid.replace('alpha.7', 'alpha.6'),
                        valid.replace('"build":20', '"build":true'), '# xdzip 0.1.0-alpha.7\n\nUnversioned notes']:
            with self.subTest(invalid=invalid):
                self.notes.write_text(invalid, encoding='utf-8')
                with self.assertRaises(ValueError): self.invoke('--check-notes')
                self.assertEqual(self.commands, [])

    def test_initial_draft_uses_reviewed_body_and_rerun_keeps_it(self):
        arguments = ['--tag', 'v0.1.0-alpha.7', '--repository', 'owner/repo', '--draft-only']
        self.invoke(*arguments)
        create_command = next(c for c in self.commands if c[:3] == ['gh', 'release', 'create'])
        snapshot = Path(create_command[create_command.index('--notes-file')+1])
        self.assertEqual(snapshot.read_text(encoding='utf-8'), self.body)
        self.assertIn('--prerelease', create_command)
        self.commands.clear()
        self.invoke(*arguments, state=dict(self.draft, body=self.body.replace('\n', '\r\n')))
        self.assertEqual(len(self.commands), 1)

    def test_changed_draft_and_public_release_are_never_silently_overwritten(self):
        for state in [dict(self.draft, body='Manually reviewed replacement'),
                      dict(self.draft, isDraft=False)]:
            with self.subTest(state=state):
                self.commands.clear()
                with self.assertRaises(ValueError):
                    self.invoke('--tag', 'v0.1.0-alpha.7', '--repository', 'owner/repo', '--draft-only', state=state)
                self.assertEqual(len(self.commands), 1)

    def test_final_publication_uses_same_notes_and_verifies_both_downloads(self):
        source = self.make_packages()
        self.invoke('--tag', 'v0.1.0-alpha.7', '--repository', 'owner/repo', '--directory', str(source),
                    state=self.draft, source=source)
        edits = [c for c in self.commands if c[:3] == ['gh', 'release', 'edit']]
        self.assertEqual(len(edits), 1)
        self.assertEqual(Path(edits[0][edits[0].index('--notes-file')+1]).read_text(encoding='utf-8'), self.body)
        self.assertIn('--prerelease', edits[0])
        self.assertIn('--latest=false', edits[0])
        self.assertEqual(sum(c[:3] == ['gh', 'release', 'download'] for c in self.commands), 2)
        self.assertEqual(sum(c[:3] == ['gh', 'release', 'view'] for c in self.commands), 3)

    def test_non_prerelease_draft_is_rejected_before_asset_changes(self):
        for state in [dict(self.draft, isPrerelease=False), dict(self.draft, isPrerelease=None),
                      dict(self.draft, isPrerelease='true'), dict(self.draft, tagName='v0.1.0-alpha.6')]:
            with self.subTest(state=state):
                self.commands.clear()
                with self.assertRaisesRegex(ValueError, 'prerelease'):
                    self.invoke('--tag', 'v0.1.0-alpha.7', '--repository', 'owner/repo', '--draft-only', state=state)
                self.assertFalse(any(c[:3] in (['gh', 'release', 'delete-asset'], ['gh', 'release', 'upload'],
                                              ['gh', 'release', 'edit']) for c in self.commands))

    def test_new_draft_state_is_checked_instead_of_assumed(self):
        with self.assertRaisesRegex(ValueError, 'prerelease'):
            self.invoke('--tag', 'v0.1.0-alpha.7', '--repository', 'owner/repo', '--draft-only',
                        created_state=dict(self.draft, isPrerelease=False))
        self.assertEqual(sum(c[:3] == ['gh', 'release', 'create'] for c in self.commands), 1)

    def test_public_state_requires_the_expected_tag_and_boolean_flags(self):
        public = dict(self.draft, isDraft=False)
        invalid_states = [dict(public, isDraft=True), dict(public, isPrerelease=False),
                          dict(public, isPrerelease='true'), dict(public, tagName='v0.1.0-alpha.6'),
                          {k: v for k, v in public.items() if k != 'isPrerelease'}, None]
        for state in invalid_states:
            with self.subTest(state=state), self.assertRaisesRegex(ValueError, 'prerelease'):
                PUBLISH.require_release_state(state, 'v0.1.0-alpha.7', draft=False, prerelease=True)

    def test_stable_release_is_published_as_latest_without_prerelease_flag(self):
        self.version = dict(display_version='0.1.0', channel='stable', build=23)
        self.body = '# xdzip 0.1.0\n\n稳定版发布说明。\n\nStable release notes.\n'
        self.notes.write_text(
            '<!-- xdzip-release {"version":"0.1.0","build":23} -->\n\n'+self.body,
            encoding='utf-8')
        self.draft = dict(tagName='v0.1.0', isDraft=True, isPrerelease=False,
                          assets=[], body=self.body)
        source = self.make_packages()
        self.invoke('--tag', 'v0.1.0', '--repository', 'owner/repo', '--directory', str(source),
                    source=source)

        create_command = next(c for c in self.commands if c[:3] == ['gh', 'release', 'create'])
        edit_command = next(c for c in self.commands if c[:3] == ['gh', 'release', 'edit'])
        self.assertNotIn('--prerelease', create_command)
        self.assertNotIn('--prerelease', edit_command)
        self.assertIn('--latest', edit_command)
        self.assertTrue(any(c[:3] == ['gh', 'release', 'list'] for c in self.commands))
        self.assertFalse(any('--latest=false' in c for c in self.commands))
        self.assertEqual(sum(c[:3] == ['gh', 'release', 'download'] for c in self.commands), 2)

    def test_stable_release_state_rejects_prerelease_or_wrong_tag(self):
        valid = dict(tagName='v0.1.0', isDraft=False, isPrerelease=False)
        PUBLISH.require_release_state(valid, 'v0.1.0', draft=False, prerelease=False)
        for state in [dict(valid, isPrerelease=True), dict(valid, tagName='v0.1.0-alpha.9'),
                      dict(valid, isDraft=True)]:
            with self.subTest(state=state), self.assertRaisesRegex(ValueError, 'stable release'):
                PUBLISH.require_release_state(state, 'v0.1.0', draft=False, prerelease=False)

    def test_stable_release_must_be_latest(self):
        with patch.object(PUBLISH, 'gh', return_value=json.dumps([
                dict(tagName='v0.1.0', isLatest=True, isPrerelease=False)])):
            PUBLISH.require_latest_stable_release('v0.1.0', 'owner/repo')
        for releases in [
                [dict(tagName='v0.1.0', isLatest=False, isPrerelease=False)],
                [dict(tagName='v0.1.0', isLatest=True, isPrerelease=True)],
                [dict(tagName='v0.1.1', isLatest=True, isPrerelease=False)]]:
            with self.subTest(releases=releases), patch.object(PUBLISH, 'gh',
                    return_value=json.dumps(releases)), self.assertRaisesRegex(ValueError, 'not marked'):
                PUBLISH.require_latest_stable_release('v0.1.0', 'owner/repo')

    def make_packages(self):
        source = self.root/'packages'
        source.mkdir()
        for suffix, _ in TARGETS.values():
            name = 'xdzip-'+self.version['display_version']+'-'+suffix
            (source/name).write_bytes(b'owned native package')
        manifest = create(source, self.version, 'owner/repo', 'a'*40)
        (source/'release.json').write_text(json.dumps(manifest), encoding='utf-8')
        (source/'SHA256SUMS').write_text(''.join(PUBLISH.sha256(p)+'  '+p.name+'\n' for p in sorted(source.iterdir())))
        return source

    def test_publication_rejects_wrong_prerelease_status(self):
        source = self.make_packages()
        with self.assertRaisesRegex(ValueError, 'prerelease'):
            self.invoke('--tag', 'v0.1.0-alpha.7', '--repository', 'owner/repo', '--directory', str(source),
                        state=self.draft, source=source, public_state=dict(self.draft, isDraft=False, isPrerelease=False))
        self.assertEqual(sum(c[:3] == ['gh', 'release', 'download'] for c in self.commands), 1)
        self.assertFalse(any(c[:3] == ['gh', 'release', 'delete'] for c in self.commands))

    def test_publication_rechecks_status_after_public_download(self):
        source = self.make_packages()
        with self.assertRaisesRegex(ValueError, 'prerelease'):
            self.invoke('--tag', 'v0.1.0-alpha.7', '--repository', 'owner/repo', '--directory', str(source),
                        state=self.draft, source=source,
                        state_after_public_download=dict(self.draft, isDraft=False, isPrerelease=False))
        self.assertEqual(sum(c[:3] == ['gh', 'release', 'download'] for c in self.commands), 2)


@unittest.skipUnless(shutil.which('pwsh'), 'PowerShell 7 is required for the native Release entry contract')
class NativeReleaseInputsTests(unittest.TestCase):
    fixture_names = (
        'XDZIP_RAR_PPM_FIXTURE', 'XDZIP_RAR_LARGE_PPM_FIXTURE', 'XDZIP_RAR_LEGACY_FIXTURE',
        'XDZIP_RAR_UNKNOWN_FIXTURE', 'XDZIP_RAR_KNOWN_EMPTY_FIXTURE',
        'XDZIP_RAR290_FIXTURE_ROOT', 'XDZIP_RAR26_FIXTURE',
    )

    def run_release(self, case):
        root = Path(__file__).resolve().parents[1]
        temporary = tempfile.TemporaryDirectory(dir=root/'build', prefix='release-input-test-')
        self.addCleanup(temporary.cleanup)
        directory = Path(temporary.name).resolve()
        (directory/'scripts').mkdir()
        shutil.copyfile(root/'scripts/ci-release.ps1', directory/'scripts/ci-release.ps1')
        shutil.copyfile(root/'scripts/ci-desktop.ps1', directory/'scripts/ci-desktop-source.ps1')
        (directory/'scripts/ci-desktop.ps1').write_text('''param([switch]$ReleaseBuild, [switch]$SeparateNativeSessions)
if (!$ReleaseBuild -or !$SeparateNativeSessions) { throw 'Missing separate release session mode' }
$tokens = $null; $errors = $null
$tree = [System.Management.Automation.Language.Parser]::ParseFile(
    (Join-Path $PSScriptRoot 'ci-desktop-source.ps1'), [ref]$tokens, [ref]$errors)
$test = $tree.Find({ param($node)
    $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and
    $node.Name -eq 'Invoke-ReleaseComponentTests'
}, $false)
. ([ScriptBlock]::Create($test.Extent.Text))
function Invoke-Checked {
    param($Program, $Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE) { throw 'Fixture command failed' }
}
Invoke-Checked python @('scripts/desktop.py', 'build')
Invoke-Checked python @('scripts/native_session_handoff.py', 'pack')
Invoke-ReleaseComponentTests -Arguments @('--release-distribution')
Invoke-Checked python @('scripts/desktop.py', 'package')
New-Item -ItemType Directory -Force 'build/release-package' | Out-Null
''', encoding='utf-8')
        capture = directory/'capture.py'
        capture.write_text('''import json, os
from pathlib import Path
import sys
root = Path.cwd()
names = json.loads(os.environ['XDZIP_RELEASE_TEST_NAMES'])
args = sys.argv[1:]
stage = ('after' if args == ['--after'] else args[1] if args[0] == 'scripts/desktop.py'
         else 'cli-'+args[1] if args[0] == 'scripts/cli.py' else args[0])
with (root/'calls.jsonl').open('a', encoding='utf-8') as stream:
    stream.write(json.dumps(dict(stage=stage, args=args,
        environment={name: os.environ.get(name) for name in names}))+'\\n')
if stage == 'scripts/prepare-rar-rust-fixtures.py':
    if os.environ['XDZIP_RELEASE_TEST_CASE'] == 'prepare-failure':
        raise SystemExit(17)
    output = root/args[args.index('--output')+1]
    output.mkdir(parents=True)
    environment = {}
    for index, name in enumerate(names[:-1]):
        path = output/(str(index)+'.rar')
        path.write_bytes(b'fixed fixture')
        environment[name] = str(path.relative_to(root))
    (output/'sources.json').write_text(json.dumps(dict(status='prepared', environment=environment)))
elif stage == 'test' and os.environ['XDZIP_RELEASE_TEST_CASE'] == 'test-failure':
    raise SystemExit(23)
elif stage == 'cli-stage-package':
    output = root/args[args.index('--output')+1]
    output.mkdir(parents=True)
    (output/'verification.json').write_bytes(b'owned CLI fixture')
''', encoding='utf-8')

        def literal(value):
            return "'"+str(value).replace("'", "''")+"'"

        harness = directory/'harness.ps1'
        harness.write_text('''$ErrorActionPreference = 'Stop'
# The commands are fixtures; exercise the real Mac orchestration on every host.
Set-Variable IsMacOS -Value $true -Force -Scope Global
Set-Variable IsWindows -Value $false -Force -Scope Global
Set-Variable IsLinux -Value $false -Force -Scope Global
$nativePython = '''+literal(sys.executable)+'''
$capture = '''+literal(capture)+'''
function python { & $nativePython $capture @args }
$failed = $false
try { & ./scripts/ci-release.ps1 -Stage Build } catch { $failed = $true; [Console]::Error.WriteLine($_.Exception.Message) }
& $nativePython $capture --after
if ($failed) { exit 1 }
''', encoding='utf-8')
        environment = dict(os.environ)
        names = [*self.fixture_names, 'XDZIP_RAR_FIXTURE_PASSWORD']
        for name in [*names, 'XDZIP_UPDATE_SIGNING_KEY_HEX', 'XDZIP_SPARKLE_SIGNING_KEY_HEX']:
            environment.pop(name, None)
        original = {self.fixture_names[0]: 'original fixture value', 'XDZIP_RAR_FIXTURE_PASSWORD': 'original test value'}
        environment.update(original, XDZIP_RELEASE_TEST_NAMES=json.dumps(names), XDZIP_RELEASE_TEST_CASE=case)
        result = subprocess.run([shutil.which('pwsh'), '-NoProfile', '-File', str(harness)],
                                cwd=directory, env=environment, capture_output=True, text=True,
                                encoding='utf-8', errors='replace', timeout=60)
        calls = [json.loads(line) for line in (directory/'calls.jsonl').read_text(encoding='utf-8').splitlines()]
        after = calls[-1]
        self.assertEqual(after['stage'], 'after')
        self.assertEqual(after['environment'], {name: original.get(name) for name in names})
        return result, calls[:-1], directory

    def test_mac_release_tests_receive_all_verified_inputs_and_keep_full_rust_scope(self):
        result, calls, directory = self.run_release('success')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([call['stage'] for call in calls], [
            'build', 'scripts/native_session_handoff.py', 'scripts/prepare-rar-rust-fixtures.py', 'test', 'package',
            'cli-stage-package', 'scripts/release_handoff.py', 'scripts/native_session_handoff.py'])
        test = calls[3]
        sources = json.loads((directory/'build/release-rar-fixtures/sources.json').read_text())
        for name, value in sources['environment'].items():
            self.assertEqual(Path(test['environment'][name]), directory/value)
        self.assertEqual(test['environment']['XDZIP_RAR_FIXTURE_PASSWORD'], 'password')
        self.assertNotIn('--skip-rust', test['args'])
        self.assertIn('--release-distribution', test['args'])
        self.assertEqual(calls[4]['environment'], calls[-1]['environment'])
        self.assertEqual(calls[5]['args'][1:4], ['stage-package', '--build-dir', 'build/desktop/cli'])
        self.assertEqual((directory/'build/release-cli/verification.json').read_bytes(), b'owned CLI fixture')

    def test_fixture_preparation_failure_prevents_tests_and_packages(self):
        result, calls, _ = self.run_release('prepare-failure')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual([call['stage'] for call in calls], ['build', 'scripts/native_session_handoff.py', 'scripts/prepare-rar-rust-fixtures.py'])

    def test_rust_test_failure_restores_environment_and_prevents_packages(self):
        result, calls, _ = self.run_release('test-failure')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual([call['stage'] for call in calls], ['build', 'scripts/native_session_handoff.py', 'scripts/prepare-rar-rust-fixtures.py', 'test'])


if __name__ == '__main__': unittest.main()
