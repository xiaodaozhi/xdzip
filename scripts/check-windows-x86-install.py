"""Install and remove the verified x86 payload on a disposable Actions runner."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import winreg

from deployment_audit import digest
from windows_arch import pe_architecture

INSTALL = r'Software\xdzip\InstallX86'


def registered(key):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as handle:
            return winreg.QueryValueEx(handle, 'Location')[0]
    except FileNotFoundError:
        return None


def check(package, runtime, log):
    if os.environ.get('GITHUB_ACTIONS') != 'true' or os.environ.get('RUNNER_ENVIRONMENT') != 'github-hosted':
        raise ValueError('Real installer checks require a disposable GitHub-hosted runner')
    if registered(INSTALL) is not None:
        raise ValueError('An existing x86 installation was found')
    old_x64 = registered(r'Software\xdzip\Install')
    flags = ['/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART']
    with tempfile.TemporaryDirectory(prefix='xdzip-x86-', dir=os.environ['RUNNER_TEMP']) as temporary:
        root = Path(temporary)/'app'
        uninstaller = root/'unins000.exe'
        expected = runtime/'xdzip.exe'
        app = root/'xdzip.exe'
        try:
            subprocess.run([package, *flags, '/DIR='+str(root), '/LOG='+str(log)], check=True, timeout=180)
            if (Path(registered(INSTALL) or '.') != root or pe_architecture(app) != 'x86'
                    or digest(app) != digest(expected)):
                raise ValueError('Installed x86 payload or registration differs')
            env = dict(os.environ, PATH=str(Path(os.environ['SystemRoot'])/'System32'))
            subprocess.run([app, '--smoke-test'], env=env, check=True, timeout=60)
        finally:
            if uninstaller.is_file():
                subprocess.run([uninstaller, *flags], check=True, timeout=120)
        if app.exists() or registered(INSTALL) is not None or registered(r'Software\xdzip\Install') != old_x64:
            raise ValueError('Uninstall left x86 state or modified the x64 registration')
    return {'status': 'passed', 'architecture': 'x86', 'package_sha256': digest(package),
            'installed_product_sha256': digest(expected)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('package', 'runtime', 'output'):
        parser.add_argument('--'+name, type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    record = check(args.package.resolve(), args.runtime.resolve(), output.with_suffix('.log'))
    output.write_text(json.dumps(record, indent=2)+'\n', encoding='utf-8')
