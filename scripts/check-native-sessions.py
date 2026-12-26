# scripts/check-native-sessions.py

"""Native window/session regression on Windows, Cocoa and X11 with a real WM."""
import argparse
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import time
from native_window_manager import OpenboxSession

ROOT = Path(__file__).resolve().parents[1]
CASES = ['windowHoverEndsBeforeRestore', 'windowHoverSensorsEndBeforeRestore',
          'nativeTrayMenuSurvivesReenable',
         'trayCaptionHoverEndsBeforeRestore',
         'desktopActivationPreservesWindowState', 'coldOpenSessionsWaitForNativeLaunch',
         'modalOpenDefersNewWindowUntilUnblocked',
         'globalSettingsKeepDraftAndAboutCallerAcrossWindows',
         'settingsOpenModeSelectionPersists',
         'sessionTabReorderingPreservesControllers',
         'closingWindowClearsTabsBeforeTrayRestore',
         'sessionLimitKeepsBackgroundTaskEntryReachable', 'independentSessionsAndOpenModes',
         'singleInstanceStructuredForwarding', 'singleInstanceConcurrentStartupAndCrashRecovery',
         'backgroundTasksKeepSessionIdentityAndSerialAdmission',
         'closedSessionRetainsPasswordPromptUntilTaskIsOpened',
         'globalQuitReturnsToPasswordTaskThenCancelsAndJoinsEverySession',
         'directoryContextExpansionReasons',
         'globalWaitForExitDoesNotCloseACompletedPageEarly']
PLATFORM_CASES = {'linux': ['linuxMainFrameOutline'], 'win32': [], 'darwin': []}
SHELL_CASES = ['shellLayoutMatrix', 'shellSettingsAccessibleActionsUpdateTheRealModel',
               'hostHasNoMainWindowAndDeduplicates', 'independentPasswordRetry',
               'independentTaskLifecycle', 'trayLossDoesNotReopenClosedResults',
               'ordinaryTaskTrayLossKeepsPromptAndHiddenMain',
               'trayLossRestoresOnlyActiveTaskWithoutOtherEntry']
COCOA_CONFLICT_CASES = ['moveConflictsUseFileActionsAndAccessibleApplyAll', 'nativeQuitMenuWithoutTask',
                        'nativeTransitionObserverFollowsSurfaceRecreation']
COCOA_RESTORE_CASES = ['cocoaMinimizeDuringFullscreenRestore']
COCOA_ENTRY_CASES = ['cocoaMinimizeAtFullscreenEntry']


def sanitized(text):
    return text.replace(str(ROOT), '<workspace>').replace(str(Path.home()), '<home>')


def run_cases(executable, cases, log, env, timeout):
    log.unlink(missing_ok=True)
    start = time.monotonic()
    command = [str(executable.resolve()), *cases, '-o', str(log)+',txt']
    timed_out = False
    try:
        result = subprocess.run(command, env=env, timeout=timeout, check=False, capture_output=True, text=True)
    except subprocess.TimeoutExpired as error:
        timed_out = True

        def decoded(value):
            return value.decode('utf-8', errors='replace') if isinstance(value, bytes) else value or ''

        result = subprocess.CompletedProcess(command, 124, decoded(error.stdout), decoded(error.stderr))
    console = sanitized(result.stdout+result.stderr)
    log.write_text(sanitized(log.read_text(encoding='utf-8', errors='replace')) if log.is_file() else console,
                   encoding='utf-8')
    log.with_suffix('.console.log').write_text(console, encoding='utf-8')
    return {'cases': cases, 'log': log.name, 'exit_code': result.returncode, 'timed_out': timed_out,
            'elapsed_ms': round((time.monotonic()-start)*1000)}


def browser_groups(cases, *, intel_macos):
    if not intel_macos:
        return [('browser', cases)]
    # The native tray-close matrix opens up to 32 sessions in a data row.
    # Give it and the other lifecycle scenarios separate deadlines.
    sessions = cases.index('globalSettingsKeepDraftAndAboutCallerAcrossWindows')
    tray_close = cases.index('closingWindowClearsTabsBeforeTrayRestore')
    session_limit = cases.index('sessionLimitKeepsBackgroundTaskEntryReachable')
    open_modes = cases.index('independentSessionsAndOpenModes')
    instance = cases.index('singleInstanceStructuredForwarding')
    background = cases.index('backgroundTasksKeepSessionIdentityAndSerialAdmission')
    password_quit = cases.index('globalQuitReturnsToPasswordTaskThenCancelsAndJoinsEverySession')
    directory = cases.index('directoryContextExpansionReasons')
    tray_case = cases[tray_close]
    return [('window', cases[:sessions]),
            ('settings', cases[sessions:tray_close]),
            ('tray-close-ordinary', [f'{tray_case}:{row}' for row in ('archives', 'loading', 'deferred-modal')]),
            ('tray-close-limit-quiet', [f'{tray_case}:limit-quiet']),
            ('tray-close-limit-tasks', [f'{tray_case}:limit-tasks']),
            ('session-limit', cases[session_limit:open_modes]),
            ('open-modes', cases[open_modes:instance]),
            ('instance', cases[instance:background]),
            ('background', cases[background:password_quit]),
            ('password-quit', cases[password_quit:directory]),
            ('directory', cases[directory:])]


def browser_runs(executable, cases, log, env):
    intel_macos = sys.platform == 'darwin' and platform.machine() == 'x86_64'
    groups = browser_groups(cases, intel_macos=intel_macos)
    if not intel_macos:
        return [run_cases(executable, groups[0][1], log, env, 150)]
    runs = [run_cases(executable, group, log.with_name(f'{log.stem}-{name}.log'), env, 150)
            for name, group in groups]
    for suffix in ('.log', '.console.log'):
        combined = '\n'.join(log.with_name(run['log']).with_suffix(suffix).read_text(encoding='utf-8') for run in runs)
        log.with_suffix(suffix).write_text(combined, encoding='utf-8')
    return runs



def shell_groups(cases, *, intel_macos):
    if not intel_macos:
        return [('shell', cases)]
    matrix_name = 'trayLossDoesNotReopenClosedResults'
    matrix = cases.index(matrix_name)
    # Keep each native window state and all trigger/active combinations.
    rows = [[f'{matrix_name}:main-{state}-{trigger}-active-{active}'
             for state in states for trigger in ('mouse', 'press', 'toggle', 'host')
             for active in (0, 1)] for states in ((0, 1), (2, 3))]
    return [('main', cases[:matrix]), ('tray-no-main-visible', rows[0]),
            ('tray-minimized-hidden', rows[1]), ('recovery', cases[matrix + 1:])]


def shell_runs(executable, cases, log, env):
    intel_macos = sys.platform == 'darwin' and platform.machine() == 'x86_64'
    groups = shell_groups(cases, intel_macos=intel_macos)
    if not intel_macos:
        return [run_cases(executable, groups[0][1], log, env, 90)]
    runs = [run_cases(executable, group, log.with_name(f'{log.stem}-{name}.log'), env, 90)
            for name, group in groups]
    for suffix in ('.log', '.console.log'):
        combined = '\n'.join(log.with_name(run['log']).with_suffix(suffix).read_text(encoding='utf-8') for run in runs)
        log.with_suffix(suffix).write_text(combined, encoding='utf-8')
    return runs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--tests', type=Path, required=True)
    parser.add_argument('--shell-tests', type=Path)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--macos-conflicts', action='store_true', help='Run the release Cocoa conflict and fullscreen cases')
    parser.add_argument('--inside-x11', action='store_true', help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.macos_conflicts and sys.platform != 'darwin':
        parser.error('The Cocoa conflict cases require macOS')
    output = args.output.resolve()
    if not output.is_relative_to(ROOT/'build') or output.suffix != '.json':
        raise ValueError('Native evidence belongs under build/')
    output.parent.mkdir(parents=True, exist_ok=True)
    log = output.with_suffix('.log')
    env = dict(os.environ)
    env['QT_QPA_PLATFORM'] = {'win32': 'windows', 'darwin': 'cocoa', 'linux': 'xcb'}[sys.platform]
    if sys.platform == 'linux' and not args.inside_x11:
        subprocess.run(['xvfb-run', '-a', sys.executable, str(Path(__file__).resolve()),
                        '--tests', str(args.tests.resolve()), '--output', str(output), '--inside-x11',
                        *(['--shell-tests', str(args.shell_tests.resolve())] if args.shell_tests else [])],
                       env=env, check=True, timeout=180)
        return
    window_manager = None
    try:
        if sys.platform == 'linux':
            window_manager = OpenboxSession(env, output.parent).start()
        cases = CASES + PLATFORM_CASES[sys.platform]
        runs = browser_runs(args.tests, cases, log, env)
        failed = any(run['exit_code'] for run in runs)
        report = dict(platform=sys.platform,
                      native_plugin=env['QT_QPA_PLATFORM'], window_manager='Openbox' if window_manager else 'system',
                      window_manager_ready_ms=window_manager.ready_ms if window_manager else None,
                      cases=cases, browser_runs=runs, timed_out=any(run['timed_out'] for run in runs),
                      limits='Native window/session automation. Not manual visual, GPU, IME or screen-reader acceptance.')
        if args.shell_tests and not failed:
            shell_log = output.with_name('shell-native.log')
            shell_env = dict(env, XDZIP_SHELL_CAPTURE_DIR=str(output.parent/'shell-native-scenes'))
            shell_results = shell_runs(args.shell_tests, SHELL_CASES, shell_log, shell_env)
            shell_result = shell_results[0] if len(shell_results) == 1 else {
                'cases': SHELL_CASES, 'log': shell_log.name,
                'exit_code': next((run['exit_code'] for run in shell_results if run['exit_code']), 0),
                'timed_out': any(run['timed_out'] for run in shell_results),
                'elapsed_ms': sum(run['elapsed_ms'] for run in shell_results)}
            report['shell_cases'] = SHELL_CASES
            report['shell_runs'] = shell_results
            report['shell_status'] = 'failed' if shell_result['exit_code'] else 'passed'
            report['shell_run'] = shell_result
            report['timed_out'] |= shell_result['timed_out']
            failed |= bool(shell_result['exit_code'])
        if args.macos_conflicts:
            # Each fullscreen sequence owns its Cocoa process and native surfaces.
            # The entry sequence may destroy its surface and must stay last.
            conflicts = [run_cases(args.tests, group, log.with_name(f'{log.stem}-macos-{name}.log'), env, 90)
                         for name, group in (('conflict', COCOA_CONFLICT_CASES), ('fullscreen-restore', COCOA_RESTORE_CASES),
                                             ('fullscreen-entry', COCOA_ENTRY_CASES))]
            report['cocoa_runs'] = conflicts
            report['timed_out'] |= any(run['timed_out'] for run in conflicts)
            failed |= any(run['exit_code'] for run in conflicts)
        report['status'] = 'failed' if failed else 'passed'
        output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
        if failed:
            raise ValueError('Native session regression failed; inspect its logs')
    finally:
        if window_manager:
            window_manager.close()


if __name__ == '__main__':
    try: main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise SystemExit('Native session validation failed: '+type(error).__name__) from None
