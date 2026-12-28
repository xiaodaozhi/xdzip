#!/usr/bin/env python3
"""Run one CTest group of the complete Shell suite."""

import argparse
import re
import subprocess
import sys


TRAY = 'trayLossDoesNotReopenClosedResults'
SHORTCUT = 'shortcutLayout'
OPERATIONS_START = 'volumeDiagnosis'
RECOVERY_START = 'configuredExtractionFooterPreservesTargetRecheck'
GROUPS = ('main', 'operations', 'recovery', 'tray-visible', 'tray-hidden', 'shortcut')
TRAY_TAGS = tuple(f'main-{state}-{trigger}-active-{active}'
                  for state in range(4) for trigger in ('mouse', 'press', 'toggle', 'host')
                  for active in (0, 1))


def discover(executable, switch):
    return subprocess.run([executable, switch], capture_output=True, check=True,
                          text=True, encoding='utf-8', errors='replace').stdout.splitlines()


def select_cases(executable, group):
    if group == 'shortcut':
        return [SHORTCUT]
    if group in ('tray-visible', 'tray-hidden'):
        prefix = f'ShellTest {TRAY} '
        tags = [line.removeprefix(prefix) for line in discover(executable, '-datatags')
                if line.startswith(prefix)]
        if len(tags) != len(TRAY_TAGS) or set(tags) != set(TRAY_TAGS):
            raise ValueError('Shell tray matrix does not match the complete row inventory')
        states = ('main-0-', 'main-1-') if group == 'tray-visible' else ('main-2-', 'main-3-')
        return [f'{TRAY}:{tag}' for tag in tags if tag.startswith(states)]
    functions = discover(executable, '-functions')
    if (len(functions) != len(set(functions)) or
            any(not re.fullmatch(r'[a-zA-Z_][a-zA-Z0-9_]*\(\)', name) for name in functions)):
        raise ValueError('Shell suite did not report a valid function list')
    names = [name[:-2] for name in functions]
    if not {TRAY, SHORTCUT, OPERATIONS_START, RECOVERY_START} <= set(names):
        raise ValueError('Shell suite did not report the expected group boundaries')
    cases = [name for name in names if name not in (TRAY, SHORTCUT)]
    operations, recovery = cases.index(OPERATIONS_START), cases.index(RECOVERY_START)
    if not 0 < operations < recovery:
        raise ValueError('Shell group boundaries do not match the discovered case order')
    return {'main': cases[:operations], 'operations': cases[operations:recovery],
            'recovery': cases[recovery:]}[group]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('executable')
    parser.add_argument('output')
    parser.add_argument('group', choices=GROUPS)
    args = parser.parse_args()
    try:
        cases = select_cases(args.executable, args.group)
    except subprocess.CalledProcessError as error:
        print(error.stderr, file=sys.stderr)
        return error.returncode
    except ValueError as error:
        print(error, file=sys.stderr)
        return 1
    return subprocess.run([args.executable, *cases, '-o', f'{args.output},txt', '-o', '-,txt']).returncode


if __name__ == '__main__':
    sys.exit(main())
