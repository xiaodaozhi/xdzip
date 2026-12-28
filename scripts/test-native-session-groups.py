#!/usr/bin/env python3
"""Check native session batching without starting a window manager."""

import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('native_sessions', ROOT / 'scripts/check-native-sessions.py')
sessions = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sessions)
probe_spec = importlib.util.spec_from_file_location(
    'macos_native_acceptance', ROOT / 'scripts/check-macos-native-acceptance.py')
probe = importlib.util.module_from_spec(probe_spec)
probe_spec.loader.exec_module(probe)
diagnostic_spec = importlib.util.spec_from_file_location(
    'macos_fullscreen_diagnostic', ROOT / 'scripts/diagnose-macos-fullscreen.py')
diagnostic = importlib.util.module_from_spec(diagnostic_spec)
diagnostic_spec.loader.exec_module(diagnostic)


class NativeSessionGroupsTest(unittest.TestCase):
    def test_fullscreen_diagnostic_retains_first_failed_attempt(self):
        with tempfile.TemporaryDirectory(dir=ROOT / 'build') as directory, \
             patch.object(diagnostic.sys, 'platform', 'darwin'), \
             patch.object(diagnostic.sys, 'argv', ['diagnose', '--tests', 'browser',
                                                   '--output', directory, '--attempts', '3']), \
             patch.object(diagnostic.native, 'run_cases', side_effect=[
                 {'exit_code': 0, 'elapsed_ms': 1}, {'exit_code': 1, 'elapsed_ms': 2}]) as run:
            with self.assertRaises(SystemExit):
                diagnostic.main()
            self.assertEqual(run.call_count, 2)
            self.assertEqual(run.call_args_list[0].args[1], sessions.COCOA_RESTORE_CASES)
            self.assertEqual(run.call_args_list[1].args[1], sessions.COCOA_ENTRY_CASES)
            report = json.loads((Path(directory) / 'fullscreen-diagnostic.json').read_text(encoding='utf-8'))
            self.assertEqual([result['exit_code'] for result in report['runs']], [0, 1])

    def test_browser_groups_keep_every_case_and_independent_deadlines(self):
        calls = []

        def run_cases(executable, cases, log, env, timeout):
            calls.append((list(cases), timeout))
            log.write_text('group log\n', encoding='utf-8')
            log.with_suffix('.console.log').write_text('console log\n', encoding='utf-8')
            return {'cases': cases, 'log': log.name, 'exit_code': 0, 'timed_out': False}

        with tempfile.TemporaryDirectory() as directory, patch.object(sessions, 'run_cases', side_effect=run_cases):
            log = Path(directory) / 'native-sessions.log'
            runs = sessions.grouped_runs(Path('browser'), sessions.browser_groups(sessions.CASES),
                                         log, {}, sessions.BROWSER_GROUP_TIMEOUT)
            self.assertEqual(len(runs), 11)
            selected = [case for group, _ in calls for case in group]
            self.assertEqual(list(dict.fromkeys(case.split(':', 1)[0] for case in selected)), sessions.CASES)
            self.assertEqual([timeout for _, timeout in calls], [150] * 11)
            self.assertEqual(calls[1][0], ['globalSettingsKeepDraftAndAboutCallerAcrossWindows',
                                          'settingsOpenModeSelectionPersists',
                                          'sessionTabReorderingPreservesControllers'])
            self.assertEqual([case for group, _ in calls[2:5] for case in group], [
                f'closingWindowClearsTabsBeforeTrayRestore:{row}' for row in
                ('archives', 'loading', 'deferred-modal', 'limit-quiet', 'limit-tasks')])
            self.assertEqual(calls[5][0], ['sessionLimitKeepsBackgroundTaskEntryReachable'])
            self.assertEqual(calls[6][0], ['independentSessionsAndOpenModes'])
            self.assertEqual(calls[7][0], ['singleInstanceStructuredForwarding',
                                          'singleInstanceConcurrentStartupAndCrashRecovery'])
            self.assertEqual(calls[8][0], ['backgroundTasksKeepSessionIdentityAndSerialAdmission',
                                          'closedSessionRetainsPasswordPromptUntilTaskIsOpened'])
            self.assertEqual(calls[9][0], ['globalQuitReturnsToPasswordTaskThenCancelsAndJoinsEverySession'])
            self.assertEqual(log.read_text(encoding='utf-8').count('group log'), 11)
            self.assertEqual(log.with_suffix('.console.log').read_text(encoding='utf-8').count('console log'), 11)

    def test_shell_groups_keep_every_case_and_independent_deadlines(self):
        calls = []

        def run_cases(executable, cases, log, env, timeout):
            calls.append((list(cases), timeout))
            log.write_text('group log\n', encoding='utf-8')
            log.with_suffix('.console.log').write_text('console log\n', encoding='utf-8')
            return {'cases': cases, 'log': log.name, 'exit_code': 0, 'timed_out': False}

        with tempfile.TemporaryDirectory() as directory, patch.object(sessions, 'run_cases', side_effect=run_cases):
            log = Path(directory) / 'shell-native.log'
            runs = sessions.grouped_runs(Path('shell'), sessions.shell_groups(sessions.SHELL_CASES),
                                         log, {}, sessions.SHELL_GROUP_TIMEOUT)
            self.assertEqual(len(runs), 4)
            self.assertEqual(calls[0][0] + calls[3][0], [case for case in sessions.SHELL_CASES
                                                         if case != 'trayLossDoesNotReopenClosedResults'])
            self.assertEqual([timeout for _, timeout in calls], [90] * 4)
            self.assertEqual([len(calls[index][0]) for index in (1, 2)], [16, 16])
            self.assertEqual(set(calls[1][0] + calls[2][0]), {
                f'trayLossDoesNotReopenClosedResults:main-{main}-{action}-active-{active}'
                for main in range(4) for action in ('mouse', 'press', 'toggle', 'host')
                for active in (0, 1)})
            self.assertEqual(log.read_text(encoding='utf-8').count('group log'), 4)
            self.assertEqual(log.with_suffix('.console.log').read_text(encoding='utf-8').count('console log'), 4)

    def test_linux_outer_deadline_covers_the_sequential_groups(self):
        with tempfile.TemporaryDirectory(dir=ROOT / 'build') as directory, \
             patch.object(sessions.sys, 'platform', 'linux'), \
             patch.object(sessions.sys, 'argv', ['native-sessions', '--tests', 'browser',
                                                 '--shell-tests', 'shell', '--output', directory + '/result.json']), \
             patch.object(sessions.subprocess, 'run') as run:
            sessions.main()
            self.assertIn('--inside-x11', run.call_args.args[0])
            self.assertEqual(run.call_args.kwargs['timeout'], 11 * 150 + 4 * 90 + 60)
            self.assertIn('linuxMainFrameOutline', sessions.browser_groups(
                sessions.CASES + sessions.PLATFORM_CASES['linux'])[-1][1])

    def test_probe_rejects_skipped_or_missing_data_rows(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            def result(name, cases):
                return {'cases': cases, 'log': name + '.log', 'exit_code': 0, 'timed_out': False, 'elapsed_ms': 1}

            browser = [result(name, cases) for name, cases in sessions.browser_groups(sessions.CASES)]
            shell = [result(name, cases) for name, cases in sessions.shell_groups(sessions.SHELL_CASES)]
            cocoa = [{'cases': cases, 'log': name + '.log', 'exit_code': 0,
                      'timed_out': False, 'elapsed_ms': 1}
                     for name, cases in (('conflict', sessions.COCOA_CONFLICT_CASES),
                                         ('restore', sessions.COCOA_RESTORE_CASES),
                                         ('entry', sessions.COCOA_ENTRY_CASES))]
            rows = {
                'directory.log': {
                    'directoryContextExpansionReasons': [f'{language}-{kind}' for language in ('zh-CN', 'en-US')
                                                          for kind in ('mouse', 'menu', 'shift-f10')],
                },
                'password-quit.log': {
                    'globalQuitReturnsToPasswordTaskThenCancelsAndJoinsEverySession': [
                        'ready-password', 'notify-send-before-password-present',
                        'post-after-password-present-control', 'other-session-notify-send-before-password-present',
                        'other-window-notify-send-before-password-present', 'notify-send-wait-resumes-password'],
                },
                'restore.log': {'cocoaMinimizeDuringFullscreenRestore': ['minimize', 'minimize-native-request-ignored',
                                                                          'restore', 'normal', 'maximize']},
                'entry.log': {'cocoaMinimizeAtFullscreenEntry': ['minimize', 'minimize-native-request-ignored',
                                                                   'restore-during-retry', 'destroy-during-retry']},
            }
            for name, tests in rows.items():
                (root / name).write_text(''.join(
                    (f'QINFO  : BrowserTest::{test}({row}) NSWindowWillExitFullScreenNotification\n'
                     f'QINFO  : BrowserTest::{test}({row}) NSWindowDidExitFullScreenNotification\n'
                     if name in ('restore.log', 'entry.log') and row != 'destroy-during-retry' else '') +
                    f'PASS   : BrowserTest::{test}({row})\n'
                    for test, values in tests.items() for row in values), encoding='utf-8')
            for runs, kind in ((browser, 'BrowserTest'), (shell, 'ShellTest')):
                for group in runs:
                    if ':' in group['cases'][0]:
                        rows = [case.split(':', 1) for case in group['cases']]
                        (root / group['log']).write_text(''.join(
                            f'PASS   : {kind}::{case}({row})\n' for case, row in rows), encoding='utf-8')
            receipt = root / 'native-sessions.json'
            receipt.write_text(json.dumps({'status': 'passed', 'shell_status': 'passed',
                                           'native_plugin': 'cocoa', 'architecture': 'arm64', 'timed_out': False,
                                           'browser_runs': browser, 'shell_run': result('shell', sessions.SHELL_CASES),
                                           'shell_runs': shell, 'cocoa_runs': cocoa}),
                               encoding='utf-8')
            self.assertTrue(probe.check(receipt, 'arm64'))
            restore = root / 'restore.log'
            original_restore = restore.read_text(encoding='utf-8')
            restore.write_text(original_restore.replace(
                'QINFO  : BrowserTest::cocoaMinimizeDuringFullscreenRestore(maximize) '
                'NSWindowDidExitFullScreenNotification\n', ''), encoding='utf-8')
            with self.assertRaisesRegex(ValueError, 'Native fullscreen exit did not finish'):
                probe.check(receipt, 'arm64')
            restore.write_text(original_restore, encoding='utf-8')
            entry = root / 'entry.log'
            entry.write_text(entry.read_text(encoding='utf-8').replace('PASS   :', 'SKIP   :', 1), encoding='utf-8')
            with self.assertRaisesRegex(ValueError, 'Incomplete native data rows'):
                probe.check(receipt, 'arm64')


if __name__ == '__main__':
    unittest.main()
