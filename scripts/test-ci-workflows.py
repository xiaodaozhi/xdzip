#!/usr/bin/env python3
"""Validate lightweight CI and the separately dispatched desktop workflows."""
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

import yaml

ROOT = Path(__file__).resolve().parents[1]
LANES = {'': 'windows-2022', '-arm': 'macos-15', '-intel': 'macos-15-intel', '-linux': 'ubuntu-24.04'}


class UniqueLoader(yaml.BaseLoader):
    def construct_mapping(self, node, deep=False):
        keys = [self.construct_object(key, deep=deep) for key, _ in node.value]
        if len(keys) != len(set(keys)):
            raise ValueError('duplicate-yaml-key')
        return super().construct_mapping(node, deep=deep)


def load(path):
    with path.open(encoding='utf-8') as source:
        return yaml.load(source, Loader=UniqueLoader)


def import_script(name, filename):
    spec = importlib.util.spec_from_file_location(name, ROOT / 'scripts' / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def validate_job_env_contexts(job):
    for value in job.get('env', {}).values():
        if re.search(r'\$\{\{[^}]*\brunner(?:\.|\[|\b)', str(value)):
            raise ValueError('runner-context-unavailable-in-job-env')


def validate_graph(jobs):
    graph = {}
    for name, job in jobs.items():
        needs = job.get('needs', [])
        if isinstance(needs, str):
            needs = [needs]
        if not isinstance(needs, list) or any(item not in jobs for item in needs):
            raise ValueError('missing-job-dependency')
        graph[name] = needs
    visiting, visited = set(), set()

    def visit(name):
        if name in visiting:
            raise ValueError('cyclic-job-dependency')
        if name in visited:
            return
        visiting.add(name)
        for dependency in graph[name]:
            visit(dependency)
        visiting.remove(name)
        visited.add(name)

    for name in graph:
        visit(name)
    return graph


class WorkflowTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = ROOT / '.github/workflows'
        files = sorted([*directory.glob('*.yml'), *directory.glob('*.yaml')])
        cls.workflows = {p.name: load(p) for p in files}
        cls.evidence = import_script('workflow_ci_evidence', 'ci-evidence.py')
        cls.plan = import_script('workflow_ci_plan', 'ci-plan.py')

    def test_all_workflows_and_cache_action_have_valid_yaml_and_job_graphs(self):
        self.assertTrue(self.workflows)
        self.assertIsInstance(load(ROOT / '.github/actions/cache-inputs/action.yml'), dict)
        for name, workflow in self.workflows.items():
            with self.subTest(workflow=name):
                self.assertIsInstance(workflow, dict)
                self.assertIn('on', workflow)
                self.assertTrue(workflow.get('jobs'))
                validate_graph(workflow['jobs'])
                for job in workflow['jobs'].values():
                    validate_job_env_contexts(job)
                    for step in job.get('steps', []):
                        target = step.get('uses', '')
                        if target.startswith('./'):
                            directory = ROOT / target[2:]
                            self.assertTrue((directory / 'action.yml').is_file() or
                                            (directory / 'action.yaml').is_file() or
                                            (directory / 'Dockerfile').is_file(), target)
                        for script in re.findall(r'(?<![\w/.-])(?:scripts|design/assets/fonts)/[\w./-]+\.(?:py|ps1|sh)',
                                                 step.get('run', '')):
                            self.assertTrue((ROOT / script).is_file(), script)

    def test_windows_x86_sdk_checks_all_sources_and_excludes_host_sql(self):
        sdk = import_script('windows_x86_sdk', 'build-qt-windows-x86.py')
        sources = sdk.source_inputs()
        self.assertEqual(set(sources), {
            'qtbase', 'qtshadertools', 'qtdeclarative', 'qtsvg',
            'qtimageformats', 'qttools', 'qttranslations',
        })
        for module, pin in sources.items():
            self.assertEqual(pin['file'], f'{module}-everywhere-src-{sdk.QT_VERSION}.tar.xz')
            self.assertRegex(pin['sha256'], r'^[0-9a-f]{64}$')

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            win = mock.Mock(name='windows_environment')
            win.name, win.pathsep = 'nt', ';'
            win.environ = {'VSCMD_ARG_TGT_ARCH': 'x86', 'PATH': ''}
            with mock.patch.object(sdk, 'ROOT', root), mock.patch.object(sdk, 'os', win), \
                    mock.patch.object(sdk, 'source_inputs', return_value=sources), \
                    mock.patch.object(sdk, 'unpack', return_value=root/'qtbase') as unpack, \
                    mock.patch.object(sdk.subprocess, 'run', return_value=subprocess.CompletedProcess([], 1)) as configure, \
                    self.assertRaisesRegex(ValueError, 'Qt qtbase failed during -S'):
                sdk.build(root/'sdk', root/'work', 2)
            unpack.assert_called_once_with(sources['qtbase'], root/'build/source-cache', root/'work')
            self.assertIn('-DFEATURE_sql=OFF', configure.call_args.args[0])

    def test_windows_x86_saves_base_sdk_before_security_then_gates_packaging(self):
        steps = self.workflows['release.yml']['jobs']['windows-x86']['steps']
        stages = {step['run'].rsplit(' ', 1)[-1]: index for index, step in enumerate(steps)
                  if 'ci-windows-x86-release.ps1 -Stage ' in step.get('run', '')}
        saves = {step['with']['key']: index for index, step in enumerate(steps)
                 if step.get('uses', '').startswith('actions/cache/save@')}
        base = saves['${{ steps.base-qt.outputs.cache-primary-key }}']
        secured = saves['${{ steps.secured-qt.outputs.cache-primary-key }}']
        self.assertLess(stages['Preflight'], stages['SDK'])
        self.assertNotIn('continue-on-error', steps[stages['Preflight']])
        self.assertLess(stages['SDK'], base)
        self.assertLess(base, stages['Prepare'])
        self.assertLess(stages['Prepare'], secured)
        self.assertLess(secured, stages['Acceptance'])
        self.assertNotIn('continue-on-error', steps[stages['Prepare']])
        self.assertNotIn('continue-on-error', steps[stages['Acceptance']])
        driver = (ROOT/'scripts/ci-windows-x86-release.ps1').read_text(encoding='utf-8')
        self.assertLess(driver.index('scripts/check-windows-update.py'), driver.index('scripts/desktop.py build'))

    def test_graph_rejects_missing_jobs_cycles_and_duplicate_yaml_keys(self):
        with self.assertRaisesRegex(ValueError, 'missing-job-dependency'):
            validate_graph({'a': {'needs': 'missing'}})
        with self.assertRaisesRegex(ValueError, 'cyclic-job-dependency'):
            validate_graph({'a': {'needs': 'b'}, 'b': {'needs': 'a'}})
        with self.assertRaisesRegex(ValueError, 'duplicate-yaml-key'):
            yaml.load('jobs:\n  a: {}\n  a: {}\n', Loader=UniqueLoader)
        with self.assertRaisesRegex(ValueError, 'runner-context-unavailable-in-job-env'):
            validate_job_env_contexts({'env': {'X': '${{ runner.temp }}/test'}})
        validate_job_env_contexts({'steps': [{'env': {'X': '${{ runner.temp }}/test'}}]})

    def test_only_lightweight_workflow_runs_on_pull_requests_and_main(self):
        ordinary = {name for name, value in self.workflows.items()
                    if 'pull_request' in value.get('on', {})}
        self.assertEqual(ordinary, {'docs.yml'})
        intel = self.workflows['macos-intel.yml']
        self.assertEqual(set(intel['on']), {'workflow_dispatch'})
        self.assertEqual(intel['jobs']['native-intel']['runs-on'], 'macos-15-intel')
        evidence = next(step for step in intel['jobs']['native-intel']['steps']
                        if step.get('name') == 'Retain validation records only')
        self.assertIn('browser-tests-shard-*.log', evidence['with']['path'])
        push_workflows = {name for name, value in self.workflows.items() if 'push' in value.get('on', {})}
        self.assertEqual(push_workflows, {'docs.yml'})
        workflow = self.workflows['docs.yml']
        self.assertEqual(workflow['name'], 'CI')
        self.assertEqual(set(workflow['on']), {'push', 'pull_request', 'workflow_dispatch'})
        self.assertEqual(workflow['on']['push']['branches'], ['main'])
        self.assertNotIn('tags', workflow['on']['push'])
        self.assertEqual(set(workflow['jobs']), {'checks'})
        runs = '\n'.join(step.get('run', '') for step in workflow['jobs']['checks']['steps'])
        self.assertEqual(workflow['jobs']['checks']['steps'][0]['with']['fetch-depth'], '0')
        for required in ['scripts/check-version-commits.py "$BASE"', 'scripts/test-version.py',
                         'cargo fmt --all -- --check', 'scripts/check-native-format.py',
                         'scripts/check-docs.py', 'scripts/check-ui-i18n.py',
                         'scripts/check-window-contracts.py', 'scripts/check-operation-components.py',
                         'scripts/test-ci-workflows.py']:
            self.assertIn(required, runs)
        for heavy in ['cargo test', 'cmake --build', 'ctest ', 'ci-desktop.ps1',
                      'check-foundation.ps1', 'scripts/ci-evidence.py', 'ci-plan.py']:
            self.assertNotIn(heavy, runs)

    def test_native_format_checks_share_the_tracked_source_inventory(self):
        foundation = self.workflows['foundation.yml']['jobs']['cpp-format']['steps']
        self.assertTrue(any('scripts/check-native-format.py' in step.get('run', '') for step in foundation))
        native_format = import_script('workflow_native_format', 'check-native-format.py')
        sources = native_format.native_sources(ROOT)
        self.assertIn('apps/desktop/shell/NativeMessages.h', sources)
        self.assertIn('apps/desktop/tests/sparkle_proxy_probe.m', sources)
        self.assertIn('apps/desktop/MacTitlebar.mm', sources)
        self.assertNotIn('apps/desktop/ArchiveFormatsGenerated.h', sources)
        self.assertNotIn('apps/desktop/tests/preferences-compat/previous/UiPreferences.cpp', sources)

    def test_strict_clippy_checks_the_whole_push_or_pull_request_tree_difference(self):
        steps = self.workflows['docs.yml']['jobs']['checks']['steps']
        step, = (step for step in steps if 'scripts/check-rust-clippy.py' in step.get('run', ''))
        self.assertEqual(step['env'], {'XDZIP_EVENT_NAME': '${{ github.event_name }}',
                                       'XDZIP_PUSH_BEFORE': '${{ github.event.before }}'})
        clippy = import_script('workflow_rust_clippy', 'check-rust-clippy.py')
        release_steps = self.workflows['release.yml']['jobs']['contracts']['steps']
        self.assertTrue(any(' '.join(clippy.STRICT_CLIPPY) in step.get('run', '')
                            for step in release_steps))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def git(*args):
                return subprocess.check_output(['git', *args], cwd=root, text=True).strip()

            def commit(path):
                (root / path).write_text(path, encoding='utf-8')
                git('add', path)
                git('-c', 'user.name=XDZip CI test', '-c', 'user.email=ci@example.invalid',
                    'commit', '-qm', path)
                return git('rev-parse', 'HEAD')

            git('init', '-qb', 'main')
            base = commit('README.md')
            rust = commit('lib.rs')
            docs = commit('notes.md')
            self.assertTrue(clippy.should_run(root, 'push', base))  # Rust changed before the last commit.
            self.assertFalse(clippy.should_run(root, 'push', rust))
            self.assertTrue(clippy.should_run(root, 'push', '0' * 40))
            self.assertTrue(clippy.should_run(root, 'workflow_dispatch', docs))
            with tempfile.TemporaryDirectory() as clone_dir:
                clone = Path(clone_dir).resolve()
                git('clone', '-q', '--depth=2', root.resolve().as_uri(), str(clone))
                self.assertTrue(clippy.should_run(clone, 'push', base))  # Fetch the missing base.
            git('branch', 'contribution')
            git('checkout', '-qb', 'target', base)
            commit('maintainers.md')
            git('-c', 'user.name=XDZip CI test', '-c', 'user.email=ci@example.invalid',
                'merge', '--no-ff', '--no-edit', 'contribution')
            self.assertTrue(clippy.should_run(root, 'pull_request', ''))
            for rust_input in ('VERSION.json', 'resources/update-trust.json',
                               'resources/ui-languages.json', 'resources/i18n/en-US.json',
                               'scripts/check-rust-codec-policy.py', 'scripts/rust-codec-policy.json',
                               'tests/fixtures/extract/example.zip'):
                (root / rust_input).parent.mkdir(parents=True, exist_ok=True)
                before = git('rev-parse', 'HEAD')
                commit(rust_input)
                self.assertTrue(clippy.should_run(root, 'push', before), rust_input)


    def test_full_workflows_are_manually_dispatched_and_keep_their_gates(self):
        for filename, scope in [('foundation.yml', 'foundation'), ('qt-components.yml', 'qt')]:
            with self.subTest(scope=scope):
                workflow = self.workflows[filename]
                self.assertEqual(set(workflow['on']), {'workflow_dispatch'})
                gate = workflow['jobs'][scope + '-gate']
                self.assertEqual(set(gate['needs']), set(self.evidence.JOBS[scope]))
                self.assertEqual(gate.get('if'), 'always() && !inputs.sdk_only && !inputs.image_only' if scope == 'foundation' else 'always()')
                if scope == 'foundation':
                    self.assertEqual(workflow['on']['workflow_dispatch']['inputs']['sdk_only']['default'], 'false')
                    self.assertEqual(workflow['on']['workflow_dispatch']['inputs']['image_only']['default'], 'false')
                    self.assertEqual(workflow['jobs']['sdk-preflight']['uses'], './.github/workflows/sdk-trial.yml')
                    self.assertEqual(workflow['jobs']['sdk-preflight']['if'], 'inputs.sdk_only && !inputs.image_only')
                    image = workflow['jobs']['image-preflight']
                    self.assertEqual(image['if'], 'inputs.image_only')
                    self.assertEqual(image['runs-on'], 'macos-15')
                    self.assertIn('check-macos-imageio.py', '\n'.join(s.get('run', '') for s in image['steps']))
                    for name in self.evidence.JOBS[scope]:
                        self.assertIn('!inputs.sdk_only', workflow['jobs'][name]['if'])
                        self.assertIn('!inputs.image_only', workflow['jobs'][name]['if'])
                runs = '\n'.join(step.get('run', '') for step in gate['steps'])
                self.assertIn('ci-evidence.py gate --scope ' + scope, runs)
                job = workflow['jobs']['bridge' if scope == 'foundation' else 'native-qt']
                save = [step for step in job['steps'] if step.get('name') == 'Save trusted dependency inputs']
                self.assertEqual(len(save), 1)
                self.assertIn("github.event_name == 'workflow_dispatch'", save[0]['if'])
                self.assertIn("github.ref == 'refs/heads/main'", save[0]['if'])

    def test_release_uses_one_manual_dispatch_and_its_own_native_build(self):
        workflow = self.workflows['release.yml']
        self.assertEqual(set(workflow['on']), {'workflow_dispatch'})
        self.assertIn('tag', workflow['on']['workflow_dispatch']['inputs'])
        self.assertNotIn('validate_only', workflow['on']['workflow_dispatch']['inputs'])
        source, freeze = workflow['jobs']['resolve']['steps'][-2:]
        self.assertIn("inputs.candidate && '1' || '0'", source['with']['fetch-depth'])
        evidence = workflow['jobs']['formal-version-evidence']
        policy = next(step for step in evidence['steps'] if step.get('with', {}).get('path') == 'release-policy')
        self.assertEqual(policy['with']['ref'], '${{ github.sha }}')
        self.assertEqual(policy['with']['path'], 'release-policy')
        notes = next(step for step in evidence['steps'] if step.get('name') == 'Check localized Microsoft Store changelogs')
        self.assertEqual(notes['env']['PYTHONPATH'], 'release-policy/scripts')
        self.assertIn('from store_listing import MAPPING, release_notes', notes['run'])
        self.assertIn('release_notes(sys.argv[1])', notes['run'])
        gate = 'python3 release-policy/scripts/check-version-commits.py --release-tag "$RELEASE_TAG"'
        self.assertIn(gate, evidence['steps'][-1]['run'])
        self.assertIn('echo "revision=', freeze['run'])
        self.assertNotIn('--bump', freeze['run'])
        self.assertEqual(workflow['jobs']['draft']['needs'], 'resolve')
        native = workflow['jobs']['native']
        preflight = workflow['jobs']['macos-signing-preflight']
        self.assertEqual(preflight['strategy']['matrix']['os'], ['macos-15'])
        intel = workflow['jobs']['intel-signing-preflight']
        self.assertEqual(intel['strategy']['matrix']['os'], ['macos-15-intel'])
        self.assertEqual(intel['steps'], preflight['steps'])
        self.assertIn('scripts/test-cli-bundle.py', '\n'.join(step.get('run', '') for step in preflight['steps']))
        jobs = workflow['jobs']
        licenses = jobs['licenses']
        self.assertEqual(licenses['needs'], 'resolve')
        self.assertIn('licenses', jobs['contracts']['needs'])
        self.assertEqual("qt-license-v1-${{ hashFiles('scripts/qt-license-sources.json') }}", licenses['steps'][1]['with']['key'])
        self.assertNotIn('restore-keys', repr(licenses))
        self.assertEqual(licenses['steps'][-4]['run'], 'python3 scripts/preflight-qt-licenses.py')
        for suffix, runner in LANES.items():
            build = jobs['native' + suffix]
            self.assertEqual(build['name'], 'native (${{ matrix.os }})')
            self.assertIn('licenses', build['needs'])
            self.assertIn("needs.licenses.result == 'success'", build['if'])
            if runner.startswith('macos'):
                precheck = ('intel' if suffix == '-intel' else 'macos') + '-signing-preflight'
                self.assertIn(precheck, build['needs'])
                self.assertIn(f"needs.{precheck}.result == 'success'", build['if'])
            self.assertEqual(build['steps'][1]['with']['artifact-ids'], "${{ needs.licenses.outputs.license_id || '0' }}")
            self.assertEqual(build['steps'][2]['run'], 'python scripts/preflight-qt-licenses.py --offline')
            self.assertEqual(next(step for step in build['steps'] if step.get('id') == 'build')
                             ['env']['XDZIP_LICENSE_OFFLINE'], '1')
            for stage in ('native', 'verify', 'native-sessions'):
                job = jobs[stage + suffix]
                self.assertEqual(job['strategy']['matrix']['os'], [runner])
                self.assertEqual(job['strategy']['fail-fast'], 'false')
                self.assertIn('receipt_id', job['outputs'])
                if stage != 'native':
                    self.assertEqual(job['needs'], ['resolve', 'native' + suffix])
                    self.assertIn("needs.native" + suffix + ".result == 'success'", job['if'])
                    field = 'session_id' if stage == 'native-sessions' else 'package_id'
                    self.assertIn('needs.native' + suffix + '.outputs.' + field, job['env']['XDZIP_HANDOFF_ID'])
                    self.assertIn('needs.native' + suffix + '.outputs.' + field.replace('_id', '_receipt'),
                                  job['env']['XDZIP_HANDOFF_SHA256'])
                    if stage == 'verify':
                        commands = [step.get('run', '') for step in job['steps']]
                        self.assertLess(commands.index('python scripts/release_handoff.py unpack'),
                                        commands.index('python scripts/release_handoff.py finish-cli'))
                        self.assertLess(commands.index('python scripts/release_handoff.py finish-cli'),
                                        commands.index('./scripts/ci-release.ps1 -Stage Verify'))
                    self.assertTrue(any('env.XDZIP_HANDOFF_ID' in step.get('with', {}).get('artifact-ids', '')
                                        for step in job['steps']))
        self.assertIn('scripts/ci-release.ps1 -Stage Build', '\n'.join(step.get('run', '') for step in native['steps']))
        jobs = workflow['jobs']
        self.assertEqual(native['permissions'], {'contents': 'read', 'actions': 'read'})
        verify = jobs['verify']
        self.assertEqual(verify['strategy']['matrix'], native['strategy']['matrix'])
        for job in (native, verify):
            self.assertIn('macos-15-intel', job['env']['XDZIP_MACOS_INTEL_CI'])
        intel_update = self.workflows['update-regression.yml']['jobs']['macos_intel']
        self.assertEqual(intel_update['runs-on'], 'macos-15-intel')
        self.assertIn('check-macos-product-update.py', '\n'.join(step.get('run', '') for step in intel_update['steps']))
        font_step = next(i for i, step in enumerate(intel_update['steps'])
                         if step.get('name') == 'Prepare and check product font tools')
        dependency_step = next(i for i, step in enumerate(intel_update['steps'])
                               if step.get('name') == 'Prepare pinned native Intel dependencies')
        self.assertLess(font_step, dependency_step)
        self.assertIn('design/assets/fonts/requirements.txt', intel_update['steps'][font_step]['run'])
        self.assertIn('from ui_fonts import tools; tools()', intel_update['steps'][font_step]['run'])
        preflight = next(i for i, step in enumerate(intel_update['steps'])
                         if step.get('name') == 'Check update fixture contracts before native dependencies')
        self.assertLess(preflight, dependency_step)
        self.assertIn('scripts/check-system-proxy-fixture.py', intel_update['steps'][preflight]['run'])
        image = (ROOT/'tests/fixtures/native/update-qt-build.Dockerfile').read_text(encoding='utf-8')
        self.assertIn('libnautilus-extension-dev', image)
        sign_steps = '\n'.join(step.get('run', '') for step in workflow['jobs']['sign']['steps'])
        self.assertIn('sign-macos-update.py --directory build/packages --architecture x86_64', sign_steps)
        self.assertIn('--require-update-signature --include-intel', sign_steps)
        self.assertEqual(verify['needs'], ['resolve', 'native'])
        self.assertIn('scripts/ci-release.ps1 -Stage Verify', '\n'.join(step.get('run', '') for step in verify['steps']))
        sessions = jobs['native-sessions']
        self.assertEqual(sessions['needs'], ['resolve', 'native'])
        self.assertEqual(sessions['strategy']['matrix']['os'], native['strategy']['matrix']['os'])
        self.assertIn("needs.native.result == 'success'", sessions['if'])
        self.assertTrue(any('scripts/ci-native-sessions.ps1' in step.get('run', '') for step in sessions['steps']))
        self.assertTrue(any('release-session-verified-' in step.get('with', {}).get('name', '') for step in sessions['steps']))
        required = ['resolve', 'windows-x86', *[stage + suffix for stage in ('native', 'verify', 'native-sessions')
                                 for suffix in LANES], 'contracts']
        for name in ('sign', 'candidate-assembly'):
            self.assertEqual(jobs[name]['needs'], required + (['recover-inputs'] if name == 'sign' else []))
            steps = jobs[name]['steps']
            self.assertTrue(any('steps.inputs.outputs.ids' in step.get('with', {}).get('artifact-ids', '')
                                for step in steps))
            self.assertTrue(any('scripts/native_session_handoff.py gate' in step.get('run', '') for step in steps))
        for job in ('publish', 'verify-public'):
            self.assertTrue(any('needs.sign.outputs.signed_id' in step.get('with', {}).get('artifact-ids', '')
                                for step in jobs[job]['steps']))
        self.assertEqual(jobs['publish']['needs'], ['resolve', 'sign', 'recover-inputs'])
        self.assertEqual(jobs['verify-public']['needs'], ['resolve', 'sign', 'publish'])
        evidence = jobs['formal-version-evidence']
        self.assertEqual(evidence['permissions'], {'contents': 'write', 'actions': 'read'})
        for condition in ("github.event_name == 'workflow_dispatch'", "github.ref == 'refs/heads/main'", '!inputs.candidate'):
            self.assertIn(condition, evidence['if'])
        self.assertIn("needs.formal-version-evidence.result == 'success'", jobs['resolve']['if'])
        self.assertEqual(jobs['resolve']['needs'], 'formal-version-evidence')
        self.assertTrue(any('release-policy/scripts/check-version-commits.py' in step.get('run', '') for step in evidence['steps']))
        for name in ['draft', 'sign', 'publish', 'verify-public']:
            self.assertIn('!inputs.candidate', jobs[name]['if'])
        for name in ['resolve', 'native', 'native-sessions', 'verify', 'contracts', 'candidate-assembly', 'candidate-download']:
            if name != 'native':
                self.assertNotIn('environment', jobs[name])
                self.assertNotIn('permissions', jobs[name])
                self.assertNotIn('secrets.', repr(jobs[name]))
            else:
                self.assertEqual(jobs[name]['permissions'], {'contents': 'read', 'actions': 'read'})
                self.assertEqual(jobs[name]['environment']['deployment'], 'false')
        self.assertIn("github.ref == 'refs/heads/main'", jobs['recover-inputs']['if'])
        self.assertIn("github.event_name == 'workflow_dispatch'", jobs['recover-inputs']['if'])
        self.assertIn('!inputs.candidate', jobs['recover-inputs']['if'])
        for job in ('draft', 'licenses', 'macos-signing-preflight', 'intel-signing-preflight'):
            self.assertIn("inputs.recover_run_id == ''", jobs[job]['if'])
        for job in ('sign', 'publish', 'verify-public', 'store-ready'):
            self.assertIn('always() && !cancelled()', jobs[job]['if'])
        self.assertEqual(jobs['sign']['environment'], 'release-signing')
        self.assertEqual(jobs['publish']['environment'], 'release-signing')
        stability = self.workflows['browser-stability.yml']
        self.assertEqual(set(stability['on']), {'workflow_dispatch'})
        self.assertIn('-BrowserStability', '\n'.join(step.get('run', '') for step in stability['jobs']['repeat']['steps']))

    def test_release_recovery_requires_original_verified_inputs(self):
        from store_assets import StoreError

        recovery = import_script('recover_release', 'recover-release.py')
        record = {'id': 17, 'head_sha': 'a' * 40, 'status': 'completed',
                  'conclusion': 'success', 'event': 'workflow_dispatch'}
        passed = ['resolve', 'draft', 'contracts', 'store-msix', *(
            f'{stage} ({lane})' for stage in ('native', 'verify', 'native-sessions')
            for lane in recovery.LANES)]
        jobs = [{'name': name, 'conclusion': 'success'} for name in passed]
        jobs += [{'name': name, 'conclusion': 'skipped'}
                 for name in ('sign', 'publish', 'verify-public', 'store-ready')]
        names = [*recovery.ARTIFACTS, 'release-snap-amd64', 'windows-store-msix-1.0.132.0-3']
        artifacts = [{'id': i, 'name': name, 'expired': False, 'digest': 'sha256:' + 'a' * 64,
                      'workflow_run': {'id': 17, 'head_sha': record['head_sha']}}
                     for i, name in enumerate(names, 1)]
        with mock.patch('builtins.print'):
            self.assertEqual(len(recovery.select_artifacts(record, jobs, artifacts, '1.0.132.0')[0]), 14)
            with self.assertRaisesRegex(StoreError, 'missing successful'):
                recovery.select_artifacts(record, jobs[1:], artifacts, '1.0.132.0')
            foreign = {**artifacts[0], 'workflow_run': {'id': 18, 'head_sha': record['head_sha']}}
            with self.assertRaisesRegex(StoreError, 'Cannot authenticate'):
                recovery.select_artifacts(record, jobs, [foreign, *artifacts[1:]], '1.0.132.0')
            with self.assertRaisesRegex(StoreError, 'unique artifact'):
                recovery.select_artifacts(record, jobs, [*artifacts, artifacts[0]], '1.0.132.0')

    @unittest.skipUnless(shutil.which('bash'), 'Resolve step uses bash')
    def test_intel_checkpoint_admission_and_transfer(self):
        jobs = self.workflows['release.yml']['jobs']
        script = jobs['resolve']['steps'][0]['run']
        env = dict(os.environ, INTEL_CHECKPOINT='true', RETRY_PROBE='false', CANDIDATE='true',
                   PUBLISH_STORE='false', QT_NETWORK_PROBE='false', QT_IMAGE_PROBE='false',
                   NATIVE_DEPENDENCIES='off', NATIVE_DEPENDENCY_RUNNER='all', RELEASE_TAG='',
                   GITHUB_REF='refs/heads/ci/isolated')
        for delta in [{}, dict(CANDIDATE='false', GITHUB_REF='refs/heads/main', RELEASE_TAG='v1.2.3'),
                      dict(GITHUB_REF='refs/heads/main'), dict(RETRY_PROBE='true'), dict(PUBLISH_STORE='true'),
                      dict(QT_NETWORK_PROBE='true'), dict(NATIVE_DEPENDENCIES='hit')]:
            result = subprocess.run([shutil.which('bash') or 'bash', '-c', script], env={**env, **delta}, capture_output=True)
            self.assertEqual(result.returncode == 0, not delta or delta.get('CANDIDATE') == 'false', delta)
        compile_job = jobs['intel-compile']
        self.assertEqual(compile_job['permissions'], {'contents': 'read', 'actions': 'read'})
        self.assertNotIn('secrets.', repr(compile_job))
        self.assertIn('inputs.intel_checkpoint', compile_job['if'])
        self.assertNotIn('overwrite', compile_job['steps'][-1]['with'])
        self.assertIn('github.run_attempt', compile_job['steps'][-1]['with']['name'])
        consumer = jobs['native-intel']
        self.assertIn('intel-compile', consumer['needs'])
        self.assertIn("needs.intel-compile.result == 'success'", consumer['if'])
        for field in ['ID', 'DIGEST', 'RECEIPT', 'ATTEMPT']:
            self.assertIn('needs.intel-compile.outputs.', consumer['env']['CHECKPOINT_' + field])
        self.assertIn('!(inputs.candidate && inputs.intel_checkpoint)', jobs['store-msix']['if'])

    def test_retry_probe_admission_and_isolation(self):
        jobs = self.workflows['release.yml']['jobs']
        script = jobs['resolve']['steps'][0]['run']
        env = dict(os.environ, INTEL_CHECKPOINT='false', RETRY_PROBE='true', CANDIDATE='true', PUBLISH_STORE='false',
                   QT_NETWORK_PROBE='false', QT_IMAGE_PROBE='false', NATIVE_DEPENDENCIES='off',
                   NATIVE_DEPENDENCY_RUNNER='all', RELEASE_TAG='', GITHUB_REF='refs/heads/ci/isolated')
        for delta in [{}, dict(RELEASE_TAG='v1.2.3'), dict(CANDIDATE='false'), dict(PUBLISH_STORE='true'),
                      dict(GITHUB_REF='refs/heads/main'), dict(GITHUB_REF='refs/tags/probe')]:
            result = subprocess.run([shutil.which('bash') or 'bash', '-c', script], env={**env, **delta}, capture_output=True)
            self.assertEqual(result.returncode == 0, not delta, delta)
        self.assertIn('!inputs.retry_probe', jobs['store-msix']['if'])
        self.assertIn('!inputs.candidate', jobs['store-ready']['if'])
        fixture = next(step for step in jobs['licenses']['steps'] if '503' in step.get('name', ''))
        self.assertIn('test_cold_recovery_and_zero_network_hit', fixture['run'])
        self.assertEqual(fixture['if'], 'inputs.candidate && inputs.retry_probe')
        steps = jobs['verify']['steps']
        stop = next(i for i, step in enumerate(steps) if 'retry probe' in step.get('run', ''))
        self.assertIn("runner.os == 'Windows' && github.run_attempt == 1", steps[stop]['if'])
        self.assertIn('unpack', steps[stop-1]['run'])
        self.assertIn('finish-cli', steps[stop+1]['run'])
        audit = jobs['candidate-assembly']['steps'][-1]
        self.assertEqual(audit['with']['path'], 'build/retry-audit.json')
        self.assertEqual(audit['if'], 'inputs.candidate && inputs.retry_probe')

    def test_optional_r2_reader_is_main_only_and_step_scoped(self):
        jobs = self.workflows['release.yml']['jobs']
        for name in ['licenses', *('native' + suffix for suffix in LANES)]:
            job = jobs[name]
            environment = job['environment']
            self.assertEqual(environment['deployment'], 'false')
            self.assertEqual(environment['name'], "${{ github.repository == 'xiaodaozhi/xdzip' && "
                             "github.ref == 'refs/heads/main' && !inputs.candidate && inputs.dependencies == 'auto' && "
                             "needs.resolve.outputs.revision == github.sha && vars.XDZIP_CI_R2_READ == 'true' && "
                             "'microsoft-store' || 'release-no-secrets' }}")
            steps = [step for step in job['steps'] if 'secrets.' in repr(step)]
            self.assertEqual(len(steps), 1)
            reader = steps[0]
            for condition in ("vars.XDZIP_CI_R2_READ == 'true'", "!inputs.candidate",
                              "github.ref == 'refs/heads/main'", "needs.resolve.outputs.revision == github.sha",
                              "inputs.dependencies == 'auto'", "steps.r2sdk.outcome == 'success'"):
                self.assertIn(condition, reader['if'])
            self.assertIn('--mode read --scope ', reader['run'])
            if name != 'licenses':
                self.assertIn('vars.XDZIP_CI_R2_QT', reader['env']['INCLUDE_QT'])
                self.assertIn('--with-qt', reader['run'])
            self.assertNotIn('continue-on-error', reader)
            self.assertNotIn('secrets.', repr(job.get('env', {})))
            self.assertNotIn('PARTNER_CENTER', repr(job))
            self.assertEqual(sorted(re.findall(r'secrets\.(\w+)', repr(job))),
                             ['R2_ACCESS_KEY_ID', 'R2_ACCOUNT_ID', 'R2_SECRET_ACCESS_KEY'])
            stage = next(step for step in job['steps'] if '--mode stage' in step.get('run', ''))
            for gate in ("vars.XDZIP_CI_R2_FILL == 'true'", '!inputs.candidate',
                         "github.ref == 'refs/heads/main'", "needs.resolve.outputs.revision == github.sha",
                         "inputs.dependencies == 'auto'"):
                self.assertIn(gate, stage['if'])
            setup = next(step for step in job['steps'] if step.get('id') == 'r2sdk')
            self.assertIn('--require-hashes', setup['run'])
            self.assertIn('XDZIP_CI_R2_FILL', setup['if'])

    def test_auto_fill_writer_is_a_separate_trusted_job(self):
        jobs = self.workflows['release.yml']['jobs']
        writer = jobs['fill-dependency-cache']
        self.assertEqual(writer['environment'], 'store-assets-init')
        for gate in ("vars.XDZIP_CI_R2_FILL == 'true'", "!inputs.candidate",
                     "github.ref == 'refs/heads/main'", "needs.resolve.outputs.revision == github.sha",
                     "inputs.dependencies == 'auto'"):
            self.assertIn(gate, writer['if'])
        self.assertEqual(writer['steps'][1]['with']['pattern'], 'dependency-fill-*')
        self.assertEqual(writer['steps'][-1]['env']['XDZIP_CI_R2_SEED_KEY'], '${{ secrets.R2_ACCESS_KEY_ID }}')
        for name in ('sign', 'publish', 'candidate-assembly'):
            self.assertNotIn('fill-dependency-cache', jobs[name]['needs'])

    def test_release_download_requires_complete_distinct_successful_producers(self):
        jobs = self.workflows['release.yml']['jobs']
        for target in ('candidate-assembly', 'sign'):
            steps = jobs[target]['steps']
            guard = next(step for step in steps if step.get('id') == 'inputs')
            self.assertEqual(guard['env']['JOBS'], '${{ toJSON(needs) }}')
            script = guard['run'].splitlines()[1:-1]
            with tempfile.TemporaryDirectory() as temp:
                output = Path(temp) / 'outputs'
                needs = {key: {'result': 'success', 'outputs': {'receipt_id': str(index)}}
                         for index, key in enumerate(jobs[target]['needs'], 1)}

                def execute(windows_x86='false'):
                    return subprocess.run([sys.executable, '-c', '\n'.join(script)], capture_output=True,
                                          env=dict(os.environ, JOBS=json.dumps(needs), GITHUB_OUTPUT=str(output),
                                                   WINDOWS_X86=windows_x86))

                self.assertEqual(execute().returncode, 0)
                self.assertEqual(len(output.read_text().strip().split(',')), 12)
                self.assertNotEqual(execute('true').returncode, 0)
                needs['windows-x86']['outputs']['asset_id'] = '999'
                output.unlink()
                self.assertEqual(execute('true').returncode, 0)
                self.assertEqual(len(output.read_text().strip().split(',')), 13)
                needs['native-arm']['result'] = 'skipped'
                self.assertNotEqual(execute().returncode, 0)
                needs['native-arm'] = needs['native-intel']
                self.assertNotEqual(execute().returncode, 0)
                del needs['native-arm']
                self.assertNotEqual(execute().returncode, 0)

    def test_production_update_keys_only_reach_the_independent_verification_step(self):
        production = self.workflows['production-update-acceptance.yml']
        self.assertEqual(set(production['on']), {'workflow_dispatch'})
        self.assertEqual(production['permissions'], {'contents': 'read'})
        self.assertEqual(set(production['jobs']), {'keys'})
        keys = production['jobs']['keys']
        self.assertEqual(keys['if'], "${{ github.ref == 'refs/heads/main' }}")
        self.assertEqual(keys['environment'], 'release-signing')
        self.assertNotIn('env', keys)
        self.assertNotIn('env', production)
        checkout, build, match, evidence = keys['steps']
        self.assertEqual(checkout['with'], {
            'ref': '${{ github.sha }}', 'persist-credentials': 'false',
        })
        self.assertIn('cargo build --locked --target-dir build/signing', build['run'])
        self.assertEqual(match['run'],
                         'python3 scripts/sign-production-update-fixtures.py '
                         '--check-only --output build/production-update/keys')
        self.assertEqual(match['env'], {
            'XDZIP_UPDATE_KEY_ID': '${{ vars.XDZIP_UPDATE_KEY_ID }}',
            'XDZIP_UPDATE_SIGNING_KEY_HEX': '${{ secrets.XDZIP_UPDATE_SIGNING_KEY_HEX }}',
            'XDZIP_SPARKLE_SIGNING_KEY_HEX': '${{ secrets.XDZIP_SPARKLE_SIGNING_KEY_HEX }}',
        })
        for step in (checkout, build, evidence):
            self.assertNotIn('secrets.', repr(step))
        self.assertTrue(evidence['uses'].startswith('actions/upload-artifact@'))
        self.assertEqual(evidence['with']['path'],
                         'build/production-update/keys/production-key-match.json')
        self.assertEqual(production['on']['workflow_dispatch'], '')

        native = self.workflows['update-regression.yml']
        self.assertEqual(set(native['jobs']), {'windows', 'linux', 'macos', 'macos_intel'})
        self.assertEqual(native['on']['workflow_dispatch']['inputs']['platform']['default'], 'all')
        self.assertNotIn('secrets.', repr(native))
        for job in native['jobs'].values():
            self.assertNotIn('environment', job)
            self.assertNotIn('--production-trust', repr(job))
        self.assertIn('Check production-signing admission with test keys only', repr(native))

    def test_candidate_network_probe_excludes_release_build_and_downstream_jobs(self):
        workflow = self.workflows['release.yml']
        inputs = workflow['on']['workflow_dispatch']['inputs']
        jobs = workflow['jobs']
        self.assertEqual(inputs['qt_network_probe']['default'], 'false')
        self.assertEqual(inputs['dependencies']['options'], ['auto', 'cold'])
        self.assertIn('[[ "$CANDIDATE" == true && "$RETRY_PROBE" == false ]]', jobs['resolve']['steps'][0]['run'])
        for job in ('native', 'macos-signing-preflight', 'contracts'):
            self.assertIn('!inputs.qt_network_probe', jobs[job]['if'])
        self.assertIn("needs.native.result == 'success'", jobs['verify']['if'])
        for target in ('candidate-assembly', 'store-msix'):
            for job in jobs[target]['needs']:
                self.assertIn(f"needs.{job}.result == 'success'", jobs[target]['if'])
        probe = jobs['candidate-qt-network-probe']
        self.assertIn('inputs.candidate && inputs.qt_network_probe', probe['if'])
        self.assertEqual(probe['needs'], 'resolve')
        self.assertEqual(probe['permissions'], {'contents': 'read', 'actions': 'read'})
        self.assertNotIn('environment', probe)
        self.assertEqual(set(probe['strategy']['matrix']['os']), {'windows-2022', 'macos-15', 'macos-15-intel'})
        self.assertIn('macos-15-intel', probe['env']['XDZIP_MACOS_INTEL_CI'])
        self.assertEqual([step['run'] for step in probe['steps'] if 'run' in step],
                         ['./scripts/ci-release.ps1 -Stage QtNetwork -QtNetworkMode $env:QT_NETWORK_MODE'])
        self.assertTrue(all(path.endswith('.json') for path in probe['steps'][-1]['with']['path'].splitlines()))
        build = next(step for step in jobs['native']['steps'] if 'ci-release.ps1 -Stage Build' in step.get('run', ''))
        self.assertEqual(build['env']['XDZIP_DEPENDENCY_MODE'], '${{ inputs.dependencies }}')
        self.assertEqual(build['env']['XDZIP_RELEASE_QT_NETWORK_TOKEN'],
                         "${{ inputs.dependencies == 'auto' && github.token || '' }}")
        self.assertIn('-DependencyMode $env:XDZIP_DEPENDENCY_MODE', build['run'])

    def test_formal_build_saves_only_fresh_dependencies_for_the_frozen_main_commit(self):
        steps = self.workflows['release.yml']['jobs']['native']['steps']
        build = next(step for step in steps if step.get('id') == 'build')
        guard = build['env']['XDZIP_SAVE_MISSES']
        for condition in ('!inputs.candidate', "inputs.dependencies == 'auto'",
                          "github.ref == 'refs/heads/main'", 'needs.resolve.outputs.revision == github.sha'):
            self.assertIn(condition, guard)
        self.assertIn("-PublishDependencies:($env:XDZIP_SAVE_MISSES -eq 'true')", build['run'])
        for key, label in [('network', 'Qt Network'), ('images', 'Qt ImageFormats'), ('sparkle', 'Sparkle')]:
            upload = next(step for step in steps if step.get('name') == 'Preserve verified ' + label)
            self.assertEqual(upload['if'], f"steps.build.outputs.{key} != ''")
            self.assertEqual(upload['with']['name'], '${{ steps.build.outputs.' + key + ' }}')
            self.assertEqual(upload['continue-on-error'], 'true')

    def test_dependency_producer_must_match_the_runner_upload_and_main_history(self):
        from ci_dependency_artifact import release_producer
        sha = '1' * 40
        repo = {'id': 1}
        artifact = {'workflow_run': {'id': 2, 'head_sha': sha, 'repository_id': 1, 'head_repository_id': 1}}
        run = {'id': 2, 'head_sha': sha, 'workflow_id': 3, 'repository': repo, 'head_repository': repo,
               'path': '.github/workflows/release.yml', 'event': 'workflow_dispatch', 'run_attempt': 1,
               'status': 'completed', 'conclusion': 'failure', 'head_branch': 'main'}
        compare = {'merge_base_commit': {'sha': sha}, 'status': 'ahead'}
        upload = {'name': 'Preserve verified Qt Network', 'conclusion': 'success'}
        job = {'name': 'native (macos-15-intel)', 'conclusion': 'success', 'steps': [upload]}
        responses = {'/actions/runs/2': run, '/compare/' + sha + '...main?per_page=1': compare,
                     '/actions/runs/2/attempts/1/jobs?per_page=50': {'jobs': [job]}}

        def trusted():
            return release_producer(responses.__getitem__, artifact, repo, {'id': 3},
                                    'macos-15-intel', 'Preserve verified Qt Network')

        self.assertTrue(trusted())
        for obj, key, other in [(job, 'name', 'native (macos-15)'), (job, 'conclusion', 'failure'),
                                (run, 'head_branch', 'candidate'), (run, 'head_sha', '2' * 40),
                                (upload, 'conclusion', 'skipped'), (upload, 'name', 'Preserve verified Sparkle'),
                                (compare, 'status', 'diverged'), (compare, 'merge_base_commit', {'sha': '2' * 40})]:
            with self.subTest(key=key, other=other), mock.patch.dict(obj, {key: other}):
                self.assertFalse(trusted())
        with mock.patch.dict(job, name='Native dependencies (macos-15-intel)'), mock.patch.dict(run, head_branch='seed'):
            self.assertTrue(trusted())

    def test_release_misses_export_only_cold_keys_and_require_image_decode(self):
        deps = import_script('release_dependencies', 'ci-release-dependencies.py')
        (ROOT/'build').mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=ROOT/'build') as folder:
            root = Path(folder)
            argv = ['prepare', '--qt-prefix', folder, '--output', folder, '--mode', 'auto', '--publish-misses']
            with (mock.patch.object(deps.sys, 'argv', argv),
                  mock.patch.object(deps, 'os', environ={'GITHUB_OUTPUT': str(root/'keys')}),
                  mock.patch.object(deps.network, 'inputs', return_value={'os': 'darwin', 'arch': 'x86_64'}),
                  mock.patch.object(deps.images, 'inputs', return_value={}),
                  mock.patch.object(deps.sparkle, 'inputs', return_value={}),
                  mock.patch.object(deps, 'prepare_network', return_value={'status': 'hit', 'key': 'old'}),
                  mock.patch.object(deps, 'prepare_sparkle', return_value={'status': 'rejected-cold', 'key': 'sdk'}),
                  mock.patch.object(deps.images, 'key', return_value='image'),
                  mock.patch.object(deps, 'start_component', return_value=(root/'missing', {'key': 'image'})),
                  mock.patch.object(deps.image_build, 'prepare', return_value={'module_sha256': {}}),
                  mock.patch.object(deps.images, 'check_decode', return_value=1) as decode,
                  mock.patch.object(deps.images, 'pack') as pack):
                deps.main()
                decode.assert_called_once()
                pack.assert_called_once()
                self.assertEqual((root/'keys').read_text().splitlines(), ['images=image', 'sparkle=sdk'])
                decode.side_effect = ValueError('decode failed')
                with self.assertRaisesRegex(ValueError, 'decode failed'):
                    deps.main()
                pack.assert_called_once()

    def test_native_dependency_probe_uses_release_runner_and_excludes_packaging(self):
        workflow = self.workflows['release.yml']
        inputs = workflow['on']['workflow_dispatch']['inputs']
        jobs = workflow['jobs']
        self.assertEqual(inputs['native_dependencies']['options'], ['off', 'seed', 'hit'])
        for name in ('native', 'macos-signing-preflight', 'contracts'):
            self.assertIn("inputs.native_dependencies == 'off'", jobs[name]['if'])
        probe = jobs['native-dependencies']
        choices = inputs['native_dependency_runner']['options']
        self.assertEqual(choices, ['all', *LANES.values()])
        default_matrix = json.dumps(choices[1:], separators=(',', ':'))
        self.assertIn(default_matrix, probe['strategy']['matrix']['os'])
        self.assertEqual(probe['permissions'], {'contents': 'read', 'actions': 'read'})
        self.assertNotIn('environment', probe)
        self.assertNotIn('secrets.', repr(probe))
        step = next(step for step in probe['steps'] if step.get('id') == 'dependencies')
        self.assertIn('-Stage Dependencies', step['run'])
        self.assertIn("$receipts.sparkle.status -ne 'hit'", step['run'])

    def test_store_verification_is_manual_and_has_no_issue_write_access(self):
        workflow = self.workflows['windows-store-verify.yml']
        self.assertEqual(set(workflow['on']), {'workflow_dispatch'})
        self.assertEqual(workflow['on']['workflow_dispatch']['inputs']['store_run_id']['required'], 'true')
        self.assertEqual(workflow['permissions'], {'contents': 'read', 'actions': 'read'})
        self.assertNotIn('permissions', workflow['jobs']['verify'])

    def test_store_msix_is_manual_and_exports_verified_package_only(self):
        workflow = self.workflows['windows-store-msix.yml']
        self.assertEqual(set(workflow['on']), {'workflow_dispatch'})
        inputs = workflow['on']['workflow_dispatch']['inputs']
        self.assertEqual(inputs['source_revision']['required'], 'true')
        self.assertEqual(workflow['permissions'], {'contents': 'read'})
        self.assertEqual(set(workflow['jobs']), {'package'})
        job = workflow['jobs']['package']
        self.assertNotIn('permissions', job)
        self.assertNotIn('environment', job)
        steps = job['steps']
        actions = {step['uses'].split('@')[0] for step in steps if 'uses' in step}
        self.assertEqual(actions, {'actions/checkout', 'actions/upload-artifact'})
        build = next(step for step in steps if step.get('id') == 'msix')
        self.assertEqual({key: value for key, value in build['env'].items() if key != 'SOURCE_REVISION'}, {
            key: '${{ vars.' + key + ' }}' for key in (
                'XDZIP_STORE_MSIX_NAME', 'XDZIP_STORE_MSIX_PUBLISHER', 'XDZIP_STORE_MSIX_PUBLISHER_DISPLAY_NAME')
        })
        archive, diagnostics = steps[-2:]
        self.assertTrue(archive['uses'].startswith('actions/upload-artifact@'))
        self.assertNotIn('if', archive)
        self.assertEqual(set(archive['with']['path'].splitlines()), {
            'build/store-msix-package/xdzip-windows-x64.msix',
            'build/store-msix-package/windows-msix.json',
            'build/store-msix-package/package-msix.json',
            'build/store-msix-package/verify.json',
            'build/store-msix-package/verify-runtime.json',
            'build/desktop/desktop-build.json',
            'build/desktop/desktop-test.json',
        })
        self.assertEqual(diagnostics['if'], 'failure()')
        self.assertTrue(diagnostics['uses'].startswith('actions/upload-artifact@'))
        for path in diagnostics['with']['path'].splitlines():
            self.assertIn(Path(path).suffix, {'.log', '.json'})

    def test_stable_snap_uses_the_same_native_build_and_protected_release(self):
        self.assertNotIn('snap-store.yml', self.workflows)
        jobs = self.workflows['release.yml']['jobs']
        self.assertIn('"$CANDIDATE" == false', jobs['resolve']['steps'][-1]['run'])
        self.assertIn('^v[0-9]+\\.[0-9]+\\.[0-9]+$', jobs['resolve']['steps'][-1]['run'])
        native = jobs['native']['steps']
        build = next(i for i, step in enumerate(native) if 'ci-release.ps1 -Stage Build' in step.get('run', ''))
        self.assertIn('ci-release-snap.sh prepare', native[build - 1]['run'])
        self.assertIn('ci-release-snap.sh pack', native[build + 1]['run'])
        self.assertEqual(native[build + 2]['with']['name'], 'release-snap-amd64')
        publish = jobs['publish']
        self.assertEqual(publish['environment'], 'release-signing')
        upload = publish['steps'][-1]
        self.assertEqual(upload['if'], "needs.resolve.outputs.snap_stable == 'true'")
        self.assertEqual(upload['env']['SOURCE_REVISION'], '${{ needs.resolve.outputs.revision }}')
        self.assertIn('release-policy/scripts/snap_store.py', upload['run'])
        self.assertIn('--verify-public', publish['steps'][-2]['run'])

    def test_workflows_do_not_start_web_browser_tests(self):
        browser_drivers = re.compile(r'playwright|chromium|webdriver|selenium', re.I)
        web_scripts = re.compile(
            r'scripts/(?:render-design-assets)\.py', re.I)
        for name, workflow in self.workflows.items():
            for job in workflow.get('jobs', {}).values():
                for step in job.get('steps', []):
                    run = step.get('run', '')
                    with self.subTest(workflow=name, step=step.get('name', 'unnamed')):
                        self.assertNotRegex(run, browser_drivers)
                        self.assertNotRegex(run, web_scripts)
                        if 'check-add-dialog.py' in run:
                            self.assertNotIn('--html', run)
                            self.assertNotIn('--native-zoom', run)
        for name in ['ci-desktop.ps1', 'check-foundation.ps1', 'ci-release.ps1']:
            content = (ROOT / 'scripts' / name).read_text(encoding='utf-8')
            with self.subTest(script=name):
                self.assertNotRegex(content, browser_drivers)
                self.assertNotRegex(content, web_scripts)
                for line in content.splitlines():
                    if 'check-add-dialog.py' in line:
                        self.assertIn('--qt-input', line)
                        self.assertNotIn('--html', line)
                        self.assertNotIn('--native-zoom', line)

    def test_lightweight_ci_uses_isolated_pinned_rust_for_formatting(self):
        job = self.workflows['docs.yml']['jobs']['checks']
        self.assertNotIn('RUSTUP_HOME', job.get('env', {}))
        steps = job['steps']
        prepare = [i for i, step in enumerate(steps)
                   if step.get('name') == 'Prepare isolated pinned Rust toolchain']
        self.assertEqual(len(prepare), 1)
        step = steps[prepare[0]]
        self.assertEqual(step['env']['RUSTUP_HOME'], '${{ runner.temp }}/xdzip-ci-rustup')
        self.assertIn('>> "$GITHUB_ENV"', step['run'])
        self.assertNotIn('continue-on-error', step)
        version = tomllib.loads((ROOT / 'rust-toolchain.toml').read_text(encoding='utf-8'))['toolchain']['channel']
        for required in [f'rustup toolchain install {version} --profile minimal --component rustfmt --component clippy',
                         f'toolchains/{version}-*/bin/rustc', 'rustup which rustc', '$RUSTUP_HOME']:
            self.assertIn(required, step['run'])
        consumers = [i for i, item in enumerate(steps)
                     if 'cargo fmt --all -- --check' in item.get('run', '')]
        self.assertEqual(len(consumers), 1)
        self.assertLess(prepare[0], consumers[0])

    def test_qt_source_uses_isolated_complete_rust_toolchain(self):
        job = self.workflows['qt-source.yml']['jobs']['source-runtime']
        self.assertEqual(job['if'], "github.ref == 'refs/heads/main'")
        steps = job['steps']
        isolation = [i for i, step in enumerate(steps)
                     if step.get('name') == 'Isolate Rust toolchain for source validation']
        build = [i for i, step in enumerate(steps)
                 if 'scripts/ci-qt-source.ps1' in step.get('run', '')]
        self.assertEqual(len(isolation), 1)
        self.assertEqual(len(build), 1)
        self.assertLess(isolation[0], build[0])
        self.assertNotIn('if', steps[isolation[0]])
        self.assertNotIn('continue-on-error', steps[isolation[0]])
        for expected in ['$env:RUNNER_TEMP', 'xdzip-qt-source-rustup',
                         'RUSTUP_HOME=', '$env:GITHUB_ENV']:
            self.assertIn(expected, steps[isolation[0]]['run'])
        version = tomllib.loads((ROOT / 'rust-toolchain.toml').read_text(encoding='utf-8'))['toolchain']['channel']
        script = (ROOT / 'scripts/ci-qt-source.ps1').read_text(encoding='utf-8')
        self.assertIn(f"'install','{version}','--profile','minimal','--component','rust-src',"
                      "'--component','rustfmt','--component','clippy'", script)

    def test_release_component_checks_use_the_candidate_and_complete_suites(self):
        workflow = self.workflows['release-components.yml']
        self.assertEqual(set(workflow['on']), {'workflow_dispatch'})
        inputs = workflow['on']['workflow_dispatch']['inputs']
        self.assertEqual(inputs['revision']['required'], 'true')
        self.assertEqual(set(inputs['platform']['options']), {
            'all', 'windows-2022', 'ubuntu-24.04', 'macos-15', 'macos-15-intel',
        })
        self.assertEqual(inputs['browser']['default'], 'false')
        self.assertEqual(inputs['shell']['default'], 'false')
        self.assertEqual(inputs['operation_visual']['default'], 'false')
        self.assertEqual(workflow['permissions'], {'contents': 'read', 'actions': 'read'})
        job = workflow['jobs']['qt-regression']
        self.assertNotIn('environment', job)
        self.assertEqual(job['env']['QT_QPA_PLATFORM'], 'offscreen')
        self.assertEqual(job['env']['QT_QUICK_BACKEND'], 'software')
        validity, checkout, identity = job['steps'][:3]
        self.assertIn('^[0-9a-f]{40}$', validity['run'])
        self.assertEqual(checkout['with'], {
            'ref': '${{ inputs.revision }}', 'persist-credentials': 'false',
        })
        self.assertIn('git rev-parse HEAD', identity['run'])
        commands = '\n'.join(step.get('run', '') for step in job['steps'])
        self.assertIn('desktop.py prepare --install-qt --install-rust --release-dependencies auto', commands)
        self.assertIn("'^qt_task_components$'", commands)
        self.assertIn("'^(qt_task_components|qt_zip_browser)$'", commands)
        self.assertIn("$targets += 'xdzip-shell-tests'", commands)
        self.assertIn("$suite += '|^qt_shell_actions(_[a-z_]+)?$'", commands)
        self.assertIn('m3ExtractionWindowsAndRealOutput m3IntegrityFailurePreservesDestinationAndCancelEndsWaiting', commands)
        self.assertIn('scripts/check-m3-operation-windows.py --input $env:XDZIP_M3_VISUAL_AUDIT', commands)
        self.assertIn('ctest --test-dir build/desktop -R $suite --no-tests=error --output-on-failure', commands)
        self.assertIn("foreach ($density in @('1.25', '2'))", commands)
        self.assertIn('$env:QT_SCALE_FACTOR = $density', commands)
        self.assertIn("ctest --test-dir build/desktop -R '^qt_task_components$' --no-tests=error --output-on-failure", commands)
        self.assertNotIn('ci-release.ps1', commands)
        self.assertNotIn('--packaging', commands)
        self.assertIn('build/review/component-source.json', job['steps'][-1]['with']['path'])
        self.assertIn('build/review/component-logs/', job['steps'][-1]['with']['path'])
        self.assertIn('build/desktop/apps/desktop/shell-actions*-tests.log', job['steps'][-1]['with']['path'])

    def test_qt_desktop_and_native_coverage_remains(self):
        source = (ROOT / 'scripts/ci-desktop.ps1').read_text(encoding='utf-8')
        for required in ['qt_zip_browser', 'until-fail:10', 'qt_task_components',
                         'check-native-sessions.py', 'check-add-dialog.py', '--qt-input']:
            with self.subTest(check=required):
                self.assertIn(required, source)
        self.assertIn('native-qt', self.workflows['qt-components.yml']['jobs'])
        self.assertEqual(self.evidence.JOBS['qt'], ['qt-plan', 'native-qt'])
        self.assertIn('browser_evidence', (ROOT / 'scripts/ci-evidence.py').read_text(encoding='utf-8'))
        self.assertNotIn('prepare-private-test.py', source)

    def test_release_shell_groups_cover_each_case_and_keep_the_deadline(self):
        shell = import_script('shell_suite', 'run-shell-suite.py')
        functions = ['first', shell.OPERATIONS_START, 'second', shell.SHORTCUT,
                     shell.RECOVERY_START, shell.TRAY, 'newCase']
        tags = [f'ShellTest {shell.TRAY} {tag}' for tag in shell.TRAY_TAGS]
        with mock.patch.object(shell, 'discover', side_effect=lambda _, switch:
                               [f'{name}()' for name in functions] if switch == '-functions' else tags):
            groups = {name: shell.select_cases('shell-tests', name) for name in shell.GROUPS}
            self.assertEqual(groups['main'] + groups['operations'] + groups['recovery'] + groups['shortcut'],
                             [name for name in functions if name != shell.TRAY and name != shell.SHORTCUT]
                             + [shell.SHORTCUT])
            self.assertEqual(len(groups['tray-visible']), 16)
            self.assertEqual(len(groups['tray-hidden']), 16)
            self.assertEqual(groups['tray-visible'] + groups['tray-hidden'],
                             [f'{shell.TRAY}:{tag}' for tag in shell.TRAY_TAGS])
            tags.pop()
            with self.assertRaisesRegex(ValueError, 'complete row inventory'):
                shell.select_cases('shell-tests', 'tray-hidden')
        cmake = (ROOT / 'apps/desktop/CMakeLists.txt').read_text(encoding='utf-8')
        self.assertIn(f"foreach(group IN ITEMS {' '.join(shell.GROUPS)})", cmake)
        self.assertIn('LABELS qt_shell_actions TIMEOUT 90', cmake)

    def test_macos_attribution_links_run_on_native_macos(self):
        steps = self.workflows['qt-components.yml']['jobs']['native-qt']['steps']
        matching = [step for step in steps if 'scripts/test-macos-attribution.py' in step.get('run', '')]
        self.assertEqual(len(matching), 1)
        self.assertEqual(matching[0].get('if'), "runner.os == 'macOS'")
        self.assertNotIn('continue-on-error', matching[0])

    def test_portable_vendor_config_runs_on_all_native_platforms(self):
        steps = self.workflows['qt-components.yml']['jobs']['native-qt']['steps']
        matching = [step for step in steps if 'DeliveryTests.test_vendor_config_real_cargo' in step.get('run', '')]
        self.assertEqual(len(matching), 1)
        self.assertNotIn('if', matching[0])
        self.assertNotIn('continue-on-error', matching[0])
        self.assertEqual(matching[0]['env']['CARGO_NET_OFFLINE'], 'true')
        self.assertEqual(matching[0]['env']['XDZIP_VENDOR_INTEGRATION'], '1')


if __name__ == '__main__':
    unittest.main()
