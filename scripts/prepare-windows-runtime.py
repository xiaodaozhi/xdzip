#!/usr/bin/env python3
"""Extract pinned Microsoft redistributables without installing an MSI or EXE."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import urllib.request
import zipfile
from deployment_audit import ROOT, digest, within
from windows_arch import pe_architecture, runtime_config_path


def fetch(record, path):
    if not path.exists():
        with urllib.request.urlopen(record['url'], timeout=120) as response:
            path.write_bytes(response.read())
    if digest(path) != record['sha256']:
        raise ValueError('Pinned runtime/tool download hash mismatch')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--architecture', choices=['x86_64', 'x86'], default='x86_64')
    args = parser.parse_args()
    output = args.output.resolve()
    if not within(output, ROOT/'build') or output == ROOT/'build':
        parser.error('Use a dedicated directory under build/')
    config = json.loads(runtime_config_path(ROOT, args.architecture).read_text())
    wix = json.loads(runtime_config_path(ROOT, 'x86_64').read_text())['wix']
    redist = output/('vc_redist.x86.exe' if args.architecture == 'x86' else 'vc_redist.x64.exe')
    machine = 'x86' if args.architecture == 'x86' else 'amd64'
    output.mkdir(parents=True, exist_ok=True)
    fetch(config, redist)
    fetch(wix, output/'wix.zip')
    tools = output/'wix'
    with zipfile.ZipFile(output/'wix.zip') as archive:
        if any(not within(tools/item.filename, tools) for item in archive.infolist()):
            raise ValueError('Unbounded tool archive')
        archive.extractall(tools)
    # Only hash-pinned build tools and supplier bytes are unpacked. Neither the
    # redistributable bootstrapper nor its MSI packages are executed/installed.
    extracted = output/'extracted'
    subprocess.run([str(tools/'dark.exe'), '-nologo', '-x', str(extracted),
                    str(redist)], check=True, stdout=subprocess.DEVNULL)
    raw = output/'raw'; raw.mkdir(exist_ok=True)
    cab = extracted/f'AttachedContainer/packages/vcRuntimeMinimum_{machine}/cab1.cab'
    subprocess.run(['expand.exe', '-F:*', str(cab), str(raw)], check=True, stdout=subprocess.DEVNULL)
    runtime = output/'runtime'; runtime.mkdir(exist_ok=True)
    for name, expected in config['files'].items():
        path = raw/(name+'_'+machine)
        if digest(path) != expected or pe_architecture(path) != args.architecture:
            raise ValueError('Extracted CRT hash mismatch')
        shutil.copyfile(path, runtime/name)
    license_file = extracted/'UX/license.rtf'
    if digest(license_file) != config['license_sha256']:
        raise ValueError('Runtime license hash mismatch')
    shutil.copyfile(license_file, runtime/'Microsoft-VC-runtime-license.rtf')
    print(f'Prepared pinned {args.architecture} app-local VC++ runtime')


if __name__ == '__main__':
    main()
