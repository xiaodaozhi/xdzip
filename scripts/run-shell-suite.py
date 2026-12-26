#!/usr/bin/env python3
"""Run the Shell tests except the tray matrix, which has its own CTest entry."""

import argparse
import re
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('executable')
    parser.add_argument('output')
    parser.add_argument('matrix_function')
    args = parser.parse_args()

    discovery = subprocess.run([args.executable, '-functions'], capture_output=True,
                               text=True, encoding='utf-8', errors='replace')
    if discovery.returncode:
        print(discovery.stderr, file=sys.stderr)
        return discovery.returncode
    functions = discovery.stdout.splitlines()
    if (len(functions) < 2 or len(functions) != len(set(functions)) or
            any(not re.fullmatch(r'[a-zA-Z_][a-zA-Z0-9_]*\(\)', name) for name in functions) or
            f'{args.matrix_function}()' not in functions):
        print('Shell suite did not report a valid and complete function list', file=sys.stderr)
        return 1
    cases = [name[:-2] for name in functions if name != f'{args.matrix_function}()']
    return subprocess.run([args.executable, *cases, '-o', f'{args.output},txt', '-o', '-,txt']).returncode


if __name__ == '__main__':
    sys.exit(main())
