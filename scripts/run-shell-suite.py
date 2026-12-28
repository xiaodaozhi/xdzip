#!/usr/bin/env python3
"""Run the Shell tests whose cases do not have their own CTest entries."""

import argparse
import re
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('executable')
    parser.add_argument('output')
    parser.add_argument('separate_functions', nargs='+')
    args = parser.parse_args()

    discovery = subprocess.run([args.executable, '-functions'], capture_output=True,
                               text=True, encoding='utf-8', errors='replace')
    if discovery.returncode:
        print(discovery.stderr, file=sys.stderr)
        return discovery.returncode
    functions = discovery.stdout.splitlines()
    separate = {f'{name}()' for name in args.separate_functions}
    if (len(functions) <= len(separate) or len(functions) != len(set(functions)) or
            any(not re.fullmatch(r'[a-zA-Z_][a-zA-Z0-9_]*\(\)', name) for name in functions) or
            not separate <= set(functions)):
        print('Shell suite did not report a valid and complete function list', file=sys.stderr)
        return 1
    cases = [name[:-2] for name in functions if name not in separate]
    return subprocess.run([args.executable, *cases, '-o', f'{args.output},txt', '-o', '-,txt']).returncode


if __name__ == '__main__':
    sys.exit(main())
