#!/usr/bin/env python3
"""Run every Qt browser test within one CTest deadline.

Offscreen runs use isolated processes; native or explicitly shared settings runs
remain serial. Test functions are discovered from Qt Test on every invocation.
"""
from __future__ import annotations

import argparse
import collections
import datetime
import json
import os
from pathlib import Path
import queue
import re
import threading
import subprocess
import sys
import time
import uuid

# Relative scheduling hints only. Unknown/new functions are always included.
WEIGHTS = {
    # Approximate relative costs from completed Windows and Ubuntu CI cases.
    # These are hints only; unlisted and newly discovered tests still run.
    'settingsChromeAndScrollbar': 128,
    'settingsChromeAndScrollbarExtended': 128,
    'filteredStreamsUseSharedBrowserAndTasks': 76,
    'settingsAllPagesLayout': 69,
    'treeMoveRejectsEverySelectedFolderAndDescendant': 66,
    'closingWindowClearsTabsBeforeTrayRestore': 65,
    'settingsAssociationFollowsSystemResult': 60,
    'settingsSelectorsHaveConsistentGeometry': 54,
    'localizedMainWindowAndMenuLayout': 52,
    'packagedAssociationSettings': 50,
    'readonlyFormatsUseSharedBrowserAndTasks': 28,
    'taskMenuScrollsAboveItsFixedClearButton': 28,
    'sessionLimitKeepsBackgroundTaskEntryReachable': 27,
    'sessionTabReorderingPreservesControllers': 25,
    'aesCryptUsesOpeningPasswordAndSharedTasks': 23,
    'nativeDragSuppressesSourceNameTooltips': 22,
    'archiveEntryEditMenus': 20,
    'singleStreamCreationUsesStableCapability': 20,
    'internalMoveDrag': 16,
    'm2LargeArchiveLatestQueryAndSourceChange': 16,
    'aboutUpdateStateLayoutAndReadOnlyActions': 15,
    'destinationStatusMatchesCreation': 15,
    'rightClickOpenAndDropAddition': 13,
    'taskMenuLabelsMatchOpenedTaskKinds': 13,
    'verifiedRasterPreviewLoadsAsynchronouslyFromAnOpaqueToken': 12,
    'directoryContextExpansionReasons': 11,
    'taskMenuProgressPreservesHoverAndFocus': 11,
    'textEnvelopesUseSharedBrowserAndTasks': 11,
    'creationPreservesSelectedDestination': 10,
    'operationHeadersUseSharedGeometry': 10,
    'readonlyFormatLabelsAndIntegrityNoteLayout': 10,
    'retainedArchiveDoesNotLeaveAutomaticWelcome': 9,
    'extendedArchiveFormatsExposeRealRenameMenu': 8,
    'globalQuitReturnsToPasswordTaskThenCancelsAndJoinsEverySession': 8,
    'settingsOpenModeSelectionPersists': 8,
    'sevenZipCreationLayout': 8,
    'tabCloseTracksWelcomeAndSessionState': 8,
    'asarArchivesUseSharedBrowserAndTasks': 7,
    'closedBrowsingStateIsDiscarded': 7,
    'backgroundTasksKeepSessionIdentityAndSerialAdmission': 6,
    'settingsWindowPersistsAndRollsBack': 5,
}
# Ubuntu uses three workers on the hosted four-core runner. Use measured
# release timings so settings, archive mutations and large views balance
# across those workers. The remaining cases default to two seconds.
LINUX_WEIGHTS = {
    'settingsChromeAndScrollbar': 55,
    'settingsChromeAndScrollbarExtended': 55,
    'filteredStreamsUseSharedBrowserAndTasks': 36,
    'treeMoveRejectsEverySelectedFolderAndDescendant': 35,
    'closingWindowClearsTabsBeforeTrayRestore': 31,
    'localizedMainWindowAndMenuLayout': 31,
    'sessionLimitKeepsBackgroundTaskEntryReachable': 18,
    'tabCloseTracksWelcomeAndSessionState': 15,
    'sessionTabReorderingPreservesControllers': 14,
    'readonlyFormatsUseSharedBrowserAndTasks': 13,
    'entryViewerShowsBeforeLoading': 12,
    'aesCryptUsesOpeningPasswordAndSharedTasks': 11,
    'entryEditorFindAndReplace': 11,
    'internalMoveDrag': 11,
    'nativeDragSuppressesSourceNameTooltips': 11,
    'archiveEntryEditMenus': 10,
    'settingsAllPagesLayout': 9,
    'taskMenuScrollsAboveItsFixedClearButton': 9,
    'destinationStatusMatchesCreation': 8,
    'rightClickOpenAndDropAddition': 8,
    'singleStreamCreationUsesStableCapability': 8,
    'archiveCommentWindowFlows': 7,
    'directoryContextExpansionReasons': 7,
    'operationHeadersUseSharedGeometry': 7,
    'packagedAssociationSettings': 6,
    'readonlyFormatLabelsAndIntegrityNoteLayout': 6,
    'retainedArchiveDoesNotLeaveAutomaticWelcome': 6,
    'settingsSelectorsHaveConsistentGeometry': 6,
    'sevenZipCreationLayout': 6,
    'taskMenuLabelsMatchOpenedTaskKinds': 6,
    'textEnvelopesUseSharedBrowserAndTasks': 6,
    'verifiedRasterPreviewLoadsAsynchronouslyFromAnOpaqueToken': 5,
    'backgroundTasksKeepSessionIdentityAndSerialAdmission': 4,
    'closedBrowsingStateIsDiscarded': 4,
    'extendedArchiveFormatsExposeRealRenameMenu': 4,
    'globalQuitReturnsToPasswordTaskThenCancelsAndJoinsEverySession': 4,
    'settingsAssociationFollowsSystemResult': 5,
    'taskMenuProgressPreservesHoverAndFocus': 6,
}
# macOS offscreen Qt timings, rounded to seconds. The long document and
# settings cases would otherwise compete on a shard with many short cases.
MACOS_WEIGHTS = {
    'settingsChromeAndScrollbar': 104,
    'settingsChromeAndScrollbarExtended': 102,
    'filteredStreamsUseSharedBrowserAndTasks': 50,
    'treeMoveRejectsEverySelectedFolderAndDescendant': 40,
    'entryViewerShowsBeforeLoading': 37,
    'settingsAllPagesLayout': 33,
    'localizedMainWindowAndMenuLayout': 32,
    'closingWindowClearsTabsBeforeTrayRestore': 31,
    'packagedAssociationSettings': 25,
    'settingsSelectorsHaveConsistentGeometry': 24,
    'settingsAssociationFollowsSystemResult': 22,
    'readonlyFormatsUseSharedBrowserAndTasks': 21,
    'aesCryptUsesOpeningPasswordAndSharedTasks': 19,
    'sessionLimitKeepsBackgroundTaskEntryReachable': 16,
    'entryEditorFindAndReplace': 14,
    'destinationStatusMatchesCreation': 14,
    'taskMenuScrollsAboveItsFixedClearButton': 13,
    'sessionTabReorderingPreservesControllers': 12,
    'taskMenuProgressPreservesHoverAndFocus': 12,
    'internalMoveDrag': 12,
    'singleStreamCreationUsesStableCapability': 11,
    'nativeDragSuppressesSourceNameTooltips': 11,
    'tabCloseTracksWelcomeAndSessionState': 11,
    'archiveEntryEditMenus': 10,
    'directoryContextExpansionReasons': 10,
    'rightClickOpenAndDropAddition': 9,
    'textEnvelopesUseSharedBrowserAndTasks': 8,
    'settingsWindowPersistsAndRollsBack': 7,
    'creationPreservesSelectedDestination': 7,
    'verifiedRasterPreviewLoadsAsynchronouslyFromAnOpaqueToken': 7,
    'archiveCommentWindowFlows': 7,
    'sevenZipCreationLayout': 6,
    'readonlyFormatLabelsAndIntegrityNoteLayout': 5,
    'taskMenuLabelsMatchOpenedTaskKinds': 5,
    'expandedImagesUseVerifiedArchiveBytesAndTheSharedInspector': 5,
    'entryEditorSavesReopensAndKeepsDirtyDraftDuringAssociatedOpen': 5,
    'sequentialContentPreviewContinuesAndCancelsOnSelection': 5,
}
VIEWER = 'entryViewerShowsBeforeLoading'
# Intel weights use the post-isolation settings fixtures. Blend a normal
# runner with the slower Release #109 profile at the same time scale.
# Allow 1.7x the probe cost for long cases cut short by the release deadline.
# Keep these independent of ARM timings, including the short-case default.
INTEL_WEIGHTS = {
    VIEWER: 50,
    'filteredStreamsUseSharedBrowserAndTasks': 153,
    'closingWindowClearsTabsBeforeTrayRestore': 147,
    'localizedMainWindowAndMenuLayout': 136,
    'settingsChromeAndScrollbarExtended': 117,
    'settingsChromeAndScrollbar': 112,
    'sessionLimitKeepsBackgroundTaskEntryReachable': 84,
    'treeMoveRejectsEverySelectedFolderAndDescendant': 76,
    'sessionTabReorderingPreservesControllers': 53,
    'tabCloseTracksWelcomeAndSessionState': 53,
    'taskMenuScrollsAboveItsFixedClearButton': 47,
    'aesCryptUsesOpeningPasswordAndSharedTasks': 47,
    'readonlyFormatsUseSharedBrowserAndTasks': 38,
    'settingsAllPagesLayout': 36,
    'archiveEntryEditMenus': 37,
    'internalMoveDrag': 31,
    'singleStreamCreationUsesStableCapability': 30,
    'settingsAssociationFollowsSystemResult': 28,
    'rightClickOpenAndDropAddition': 26,
    'entryEditorFindAndReplace': 24,
    'readonlyFormatLabelsAndIntegrityNoteLayout': 24,
    'destinationStatusMatchesCreation': 24,
    'taskMenuLabelsMatchOpenedTaskKinds': 23,
    'sevenZipCreationLayout': 23,
    'archiveCommentWindowFlows': 23,
    'packagedAssociationSettings': 22,
    'creationPreservesSelectedDestination': 22,
    'directoryContextExpansionReasons': 25,
    'settingsSelectorsHaveConsistentGeometry': 20,
    'textEnvelopesUseSharedBrowserAndTasks': 20,
    'operationHeadersUseSharedGeometry': 19,
    'retainedArchiveDoesNotLeaveAutomaticWelcome': 18,
    'nativeDragSuppressesSourceNameTooltips': 17,
    'closedBrowsingStateIsDiscarded': 17,
    'entryEditorSavesReopensAndKeepsDirtyDraftDuringAssociatedOpen': 16,
    'browserEmptyStates': 16,
    'verifiedRasterPreviewLoadsAsynchronouslyFromAnOpaqueToken': 15,
    'globalQuitReturnsToPasswordTaskThenCancelsAndJoinsEverySession': 15,
    'extendedArchiveFormatsExposeRealRenameMenu': 18,
    'createOptionsLayoutSettles': 14,
    'settingsWindowPersistsAndRollsBack': 14,
    'asarArchivesUseSharedBrowserAndTasks': 14,
    'accentSelectorUpdatesOpenWindows': 13,
    'taskMenuProgressPreservesHoverAndFocus': 13,
    'backgroundTasksKeepSessionIdentityAndSerialAdmission': 12,
}
FUNCTION = re.compile(r'^[A-Za-z_]\w*\(\)$')
ENTERED = re.compile(r'^INFO\s+: BrowserTest::(\w+)\(\) entering\s*$', re.MULTILINE)


class WindowsJob:
    """Contain test descendants in a Windows job with kill-on-close enabled.

    Supported Windows versions allow nested jobs. If setup or assignment fails,
    fail the suite rather than leave a timed-out worker running unattended.
    """

    def __init__(self):
        self.handle = None
        if os.name != 'nt':
            return
        import ctypes
        from ctypes import wintypes

        class BasicLimits(ctypes.Structure):
            _fields_ = [('process_time', ctypes.c_longlong), ('job_time', ctypes.c_longlong),
                        ('flags', wintypes.DWORD), ('minimum_working_set', ctypes.c_size_t),
                        ('maximum_working_set', ctypes.c_size_t), ('active_process_limit', wintypes.DWORD),
                        ('affinity', ctypes.c_size_t), ('priority_class', wintypes.DWORD),
                        ('scheduling_class', wintypes.DWORD)]

        class IoCounters(ctypes.Structure):
            _fields_ = [(name, ctypes.c_ulonglong) for name in (
                'reads', 'writes', 'other', 'read_bytes', 'write_bytes', 'other_bytes')]

        class ExtendedLimits(ctypes.Structure):
            _fields_ = [('basic', BasicLimits), ('io', IoCounters),
                        ('process_memory', ctypes.c_size_t), ('job_memory', ctypes.c_size_t),
                        ('peak_process_memory', ctypes.c_size_t), ('peak_job_memory', ctypes.c_size_t)]

        self.kernel = ctypes.WinDLL('kernel32', use_last_error=True)
        self.kernel.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
        self.kernel.CreateJobObjectW.restype = wintypes.HANDLE
        self.kernel.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int,
                                                        ctypes.c_void_p, wintypes.DWORD]
        self.kernel.SetInformationJobObject.restype = wintypes.BOOL
        self.kernel.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
        self.kernel.AssignProcessToJobObject.restype = wintypes.BOOL
        self.kernel.CloseHandle.argtypes = [wintypes.HANDLE]
        self.kernel.CloseHandle.restype = wintypes.BOOL
        self.handle = self.kernel.CreateJobObjectW(None, None)
        if not self.handle:
            raise ctypes.WinError(ctypes.get_last_error())
        limits = ExtendedLimits()
        limits.basic.flags = 0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        if not self.kernel.SetInformationJobObject(self.handle, 9, ctypes.byref(limits),
                                                   ctypes.sizeof(limits)):
            error = ctypes.get_last_error()
            self.close()
            raise ctypes.WinError(error)

    def assign(self, process):
        if self.handle is None:
            return
        import ctypes
        if not self.kernel.AssignProcessToJobObject(self.handle, int(process._handle)):
            raise ctypes.WinError(ctypes.get_last_error())

    def close(self):
        if self.handle is not None:
            self.kernel.CloseHandle(self.handle)
            self.handle = None


class Processes:
    def __init__(self):
        self.job = WindowsJob()
        self.items = []

    def start(self, *args, **kwargs):
        process = subprocess.Popen(*args, **kwargs)
        self.items.append(process)
        self.job.assign(process)
        return process

    def close(self):
        # Closing the job also terminates surviving descendants on Windows.
        self.job.close()
        for process in self.items:
            if process.poll() is None:
                try:
                    process.terminate()
                except ProcessLookupError:
                    pass
        for process in self.items:
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()


def discover(command, env, cwd):
    discovery_env = env.copy()
    discovery_env.pop('XDZIP_BROWSER_TIMING_DIR', None)
    processes = Processes()
    try:
        process = processes.start([*command, '-functions'], env=discovery_env, cwd=cwd,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        stdout, stderr = process.communicate()
        if process.returncode:
            raise RuntimeError('Qt Test discovery failed: ' + stderr.decode('utf-8', 'replace').strip())
    finally:
        processes.close()
    lines = [line.strip() for line in stdout.decode('utf-8', 'replace').splitlines() if line.strip()]
    if not lines or any(not FUNCTION.fullmatch(line) for line in lines):
        raise RuntimeError('Qt Test returned an invalid or empty function list')
    names = [line[:-2] for line in lines]
    if len(names) != len(set(names)):
        raise RuntimeError('Qt Test returned duplicate functions')
    return names


def hosted_intel():
    return (sys.platform == 'darwin' and os.environ.get('GITHUB_ACTIONS') == 'true'
            and os.environ.get('XDZIP_MACOS_INTEL_CI') == '1')


def worker_count():
    available = os.cpu_count() or 2
    if hasattr(os, 'sched_getaffinity'):
        try:
            available = len(os.sched_getaffinity(0))
        except OSError:
            pass
    # The three ARM shards spent 906s in aggregate, including independent
    # Qt event-loop waits. Intel regressed with five concurrent renderers.
    if hosted_intel():
        return min(4, max(2, available))
    if sys.platform == 'darwin' and os.environ.get('GITHUB_ACTIONS') == 'true' and available >= 3:
        return 5
    # Leave a core for Qt and codec helper processes on other small runners.
    return min(4, max(2, available - 1))


def partition(names):
    groups = [[] for _ in range(min(worker_count(), len(names)))]
    weights = [0] * len(groups)
    costs, default = (MACOS_WEIGHTS, 1) if sys.platform == 'darwin' else (WEIGHTS, 2)
    if sys.platform == 'linux' and os.environ.get('GITHUB_ACTIONS') == 'true':
        costs = LINUX_WEIGHTS
    if hosted_intel():
        costs, default = INTEL_WEIGHTS, 3
    # Seed separate workers for the two scrollbar matrices and the stream
    # matrix even when localized windows have higher measured Intel costs.
    seeds = ('settingsChromeAndScrollbar', 'settingsChromeAndScrollbarExtended',
             'filteredStreamsUseSharedBrowserAndTasks')

    def priority(name):
        return (0, seeds.index(name)) if name in seeds else (1, -costs.get(name, default))

    for name in sorted(names, key=priority):
        index = min(range(len(groups)), key=weights.__getitem__)
        groups[index].append(name)
        weights[index] += costs.get(name, default)
    order = {name: index for index, name in enumerate(names)}
    for group in groups:
        group.sort(key=order.__getitem__)
    return groups


def write_manifest(path, data):
    if path is None:
        return
    temporary = path.with_suffix('.tmp')
    temporary.write_text(json.dumps(data, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    temporary.replace(path)


def run_suite(command, output, env=None, cwd=None):
    env = os.environ.copy() if env is None else env.copy()
    output = Path(output).resolve()
    cwd = str(cwd or output.parent)
    output.parent.mkdir(parents=True, exist_ok=True)
    # Native windows and caller-owned settings cannot safely be shared by shards.
    offscreen = env.get('QT_QPA_PLATFORM', '').split(':', 1)[0].lower() == 'offscreen'
    auditing = any(name.startswith('XDZIP_') and '_AUDIT' in name and value
                   for name, value in env.items())
    parallel = offscreen and not env.get('XDZIP_SETTINGS_PATH') and not auditing
    processes = Processes()
    consoles = []
    try:
        if not parallel:
            process = processes.start([*command, '-v1', '-o', str(output) + ',txt'], env=env, cwd=cwd)
            return process.wait()
        names = discover(command, env, cwd)
        # The 390k-line editable document has a separate load deadline. Give
        # it exclusive CPU on Intel, still inside the same CTest deadline.
        exclusive = hosted_intel() and VIEWER in names
        groups = ([[VIEWER]] + partition([name for name in names if name != VIEWER])
                  if exclusive else partition(names))
        suite_id = str(uuid.uuid4())
        timing_dir = Path(env['XDZIP_BROWSER_TIMING_DIR']).resolve() if env.get('XDZIP_BROWSER_TIMING_DIR') else None
        manifest_path = timing_dir / ('browser-suite-' + suite_id + '.json') if timing_dir else None
        if timing_dir:
            timing_dir.mkdir(parents=True, exist_ok=True)
        manifest = {'schema_version': 1, 'suite_id': suite_id, 'status': 'running',
                    'started_at': datetime.datetime.now(datetime.timezone.utc).isoformat(),
                    'functions': len(names), 'shards': []}
        output.write_text('Qt browser suite running in isolated offscreen processes.\n', encoding='utf-8')
        logs = []
        start = time.monotonic()
        completed = queue.SimpleQueue()
        pending = set()
        failed = False

        def observe_exit(index, process, launched):
            # A separate waiter timestamps each exit even if validation of another log is slow.
            try:
                result = process.wait()
                completed.put((index, result, datetime.datetime.now(datetime.timezone.utc).isoformat(),
                               round((time.monotonic() - launched) * 1000)))
            except Exception as error:
                completed.put(error)

        def finish():
            nonlocal failed
            record = completed.get()
            if isinstance(record, Exception):
                raise record
            index, result, exited, elapsed = record
            pending.remove(index)
            group, log = groups[index], logs[index]
            consoles[index].close()
            content = log.read_text(encoding='utf-8', errors='replace') if log.exists() else ''
            counts = collections.Counter(ENTERED.findall(content))
            missing = [name for name in group if counts[name] != 1]
            extra = sorted(set(counts) - set(group) - {'initTestCase', 'cleanupTestCase'})
            valid = result == 0 and not missing and not extra
            failed |= not valid
            manifest['shards'][index].update(status='passed' if valid else 'failed',
                                              exit_code=result, exited_at=exited, elapsed_ms=elapsed,
                                               missing_or_duplicate=missing, extra=extra)
            write_manifest(manifest_path, manifest)
            if not valid:
                print(f'Browser shard {index} failed: exit={result}, '
                      f'missing_or_duplicate={missing}, extra={extra}', file=sys.stderr)

        for index, group in enumerate(groups):
            if exclusive and index == 1:
                finish()
            log = output.with_name(output.stem + f'-shard-{index}.log')
            # A failed or silent launch must never reuse a previous run's results.
            log.write_text('', encoding='utf-8')
            console = output.with_name(output.stem + f'-shard-{index}.console.log').open('wb')
            consoles.append(console)
            logs.append(log)
            child_env = env.copy()
            if timing_dir:
                shard_timing = timing_dir / f'browser-suite-{suite_id}-shard-{index}'
                shard_timing.mkdir(parents=True, exist_ok=True)
                child_env['XDZIP_BROWSER_TIMING_DIR'] = str(shard_timing)
            manifest['shards'].append({'index': index, 'functions': group,
                                       'timing_directory': shard_timing.name if timing_dir else None,
                                       'phase': 'exclusive' if exclusive and index == 0 else 'parallel',
                                       'started_at': datetime.datetime.now(datetime.timezone.utc).isoformat(),
                                       'status': 'running'})
            write_manifest(manifest_path, manifest)
            pending.add(index)
            launched = time.monotonic()
            process = processes.start([*command, *group, '-v1', '-o', str(log) + ',txt'], env=child_env,
                                      cwd=cwd, stdout=console, stderr=subprocess.STDOUT)
            manifest['shards'][index]['process_id'] = process.pid
            write_manifest(manifest_path, manifest)
            threading.Thread(target=observe_exit, args=(index, process, launched), daemon=True).start()
        while pending:
            finish()
        with output.open('w', encoding='utf-8', newline='\n') as combined:
            for index, log in enumerate(logs):
                combined.write(f'\n--- Browser shard {index} ---\n')
                if log.exists():
                    combined.write(log.read_text(encoding='utf-8', errors='replace'))
        manifest.update(status='failed' if failed else 'passed',
                        elapsed_ms=round((time.monotonic() - start) * 1000))
        write_manifest(manifest_path, manifest)
        print(f'Browser suite: {len(names)} functions, {len(groups)} shards, '
              f'{manifest["elapsed_ms"] / 1000:.2f}s, {manifest["status"]}')
        return 1 if failed else 0
    finally:
        processes.close()
        for console in consoles:
            if not console.closed:
                console.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--executable', required=True)
    parser.add_argument('--output', required=True)
    args = parser.parse_args()
    try:
        return run_suite([str(Path(args.executable).resolve())], args.output)
    except (OSError, RuntimeError, ValueError) as error:
        print(f'Browser suite runner: {error}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main())
