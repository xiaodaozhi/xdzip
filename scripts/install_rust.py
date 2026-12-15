"""Install the pinned release toolchain, retrying only transient downloads."""
import argparse
import os
import shutil
import subprocess
import sys
import time

from desktop_environment import locked_rust_version


def install(*, minimal=False, env=None):
    env = os.environ if env is None else env
    rustup = shutil.which('rustup', path=env.get('PATH'))
    if not rustup:
        raise ValueError('Install rustup and expose it in PATH before using --install-rust.')
    command = [rustup, 'toolchain', 'install', locked_rust_version(), '--profile', 'minimal']
    if not minimal:
        command += ['--component', 'rustfmt', '--component', 'clippy']
    delays = (5, 15)
    for attempt in range(len(delays) + 1):
        result = subprocess.run(command, env=env, stderr=subprocess.PIPE, text=True, errors='replace')
        if not result.returncode:
            return
        message = result.stderr.lower()
        transient = any(marker in message for marker in (
            'dns error', 'failed to lookup address', 'temporary failure in name resolution',
            'connection reset', 'connection timed out', 'operation timed out', 'request timed out'))
        if not transient or attempt == len(delays):
            print(result.stderr, file=sys.stderr, end='')
            raise ValueError(f'Pinned Rust installation failed with exit code {result.returncode}')
        delay = delays[attempt]
        print(f'Rust download network error, retrying in {delay}s', file=sys.stderr, flush=True)
        time.sleep(delay)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--minimal', action='store_true', help='Omit rustfmt and clippy')
    try:
        install(minimal=parser.parse_args().minimal)
    except ValueError as error:
        sys.exit(str(error))
