#!/usr/bin/env python3
"""Build the pinned Qt SDK for Windows x86 with a matching MSVC environment."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from desktop_environment import QT_VERSION
from qt_network_security import ROOT
from qt_image_security import unpack
from windows_arch import pe_architecture

MODULES = ('qtbase', 'qtshadertools', 'qtdeclarative', 'qtsvg', 'qtimageformats',
           'qttools', 'qttranslations')


def source_inputs():
    pins = json.loads((ROOT/'scripts/corresponding-sources.json').read_bytes())
    items = {item['module']: item for item in (*pins['archives'], *pins['build_tools'])}
    if pins['qt_version'] != QT_VERSION or set(MODULES) != items.keys():
        raise ValueError('Windows x86 Qt source pins differ from the required module inventory')
    return items


def build(prefix, work, parallel):
    if os.name != 'nt' or os.environ.get('VSCMD_ARG_TGT_ARCH') != 'x86':
        raise ValueError('Use the MSVC x86 developer environment')
    core = prefix/'bin/Qt6Core.dll'
    if (core.is_file() and (prefix/'translations/qt_zh_CN.qm').is_file()
            and (prefix/'sbom/qtbase-6.8.2.spdx.json').is_file()):
        if pe_architecture(core) != 'x86':
            raise ValueError('Existing Qt SDK has the wrong PE machine')
        return
    cache = ROOT/'build/source-cache'
    cache.mkdir(parents=True, exist_ok=True)
    items = source_inputs()
    work.mkdir(parents=True, exist_ok=True)
    # The Qt tarballs are independent repositories. Avoid using XDZip's Git
    # revision in their SPDX package identity when extracted inside build/.
    os.environ['PATH'] = str(prefix/'bin') + os.pathsep + os.environ['PATH']
    environment = dict(os.environ, GIT_CEILING_DIRECTORIES=str(work))
    for module in MODULES:
        print('Preparing Windows x86 '+module, flush=True)
        source = unpack(items[module], cache, work)
        obj = work/('b-'+module)
        flags = {
            # Build with the required TLS backend and bundled codec libraries.
            # Host database SDKs (for example runner PostgreSQL) may be x64.
            'qtbase': ['-DFEATURE_openssl=OFF', '-DFEATURE_sql=OFF',
                       '-DFEATURE_system_zlib=OFF', '-DFEATURE_system_pcre2=OFF',
                       '-DFEATURE_system_png=OFF', '-DFEATURE_system_jpeg=OFF'],
            'qtdeclarative': ['-DFEATURE_quickcontrols2_fluentwinui3=OFF'],
            'qttools': ['-DFEATURE_assistant=OFF', '-DFEATURE_designer=OFF',
                        '-DFEATURE_qdoc=OFF', '-DFEATURE_linguist=ON'],
        }.get(module, [])
        commands = [
            ['cmake', '-S', source, '-B', obj, '-G', 'Ninja', '-Wno-dev', '-DCMAKE_BUILD_TYPE=Release',
             '-DQT_BUILD_TESTS=OFF', '-DQT_BUILD_EXAMPLES=OFF', '-DCMAKE_POLICY_VERSION_MINIMUM=3.16',
             '-DCMAKE_PREFIX_PATH='+str(prefix), '-DCMAKE_INSTALL_PREFIX='+str(prefix), *flags],
            ['cmake', '--build', obj, '--parallel', str(parallel)],
            ['cmake', '--install', obj],
        ]
        log = work/(module+'.log')
        with log.open('wb') as output:
            for command in commands:
                result = subprocess.run(command, stdout=output, stderr=subprocess.STDOUT, env=environment)
                if result.returncode:
                    raise ValueError(f'Qt {module} failed during {command[1]}. See {log.name}.')
    if pe_architecture(core) != 'x86' or not (prefix/'translations/qt_zh_CN.qm').is_file():
        raise ValueError('Incomplete Windows x86 Qt SDK')
    for path in sorted((prefix/'sbom').glob('*.spdx')):
        subprocess.run([sys.executable, '-m', 'spdx_tools.spdx.clitools.pyspdxtools',
                        '-i', str(path), '-o', str(path.with_suffix('.spdx.json'))], check=True)
    print(f'Prepared Qt {QT_VERSION} for Windows x86')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--prefix', required=True, type=Path)
    parser.add_argument('--work', required=True, type=Path)
    parser.add_argument('--parallel', default=6, type=int, choices=range(1, 13))
    args = parser.parse_args()
    build(args.prefix.resolve(), args.work.resolve(), args.parallel)
