#!/usr/bin/env python3
"""Build a relocatable Linux/x86_64 Qt runtime directory from our trusted build.

Only explicit SDK files are copied; host graphics/glibc/desktop libraries remain OS
requirements. ldd inspects our own executable/SDK only, never user-supplied inputs.
"""
import argparse
import functools
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
from deployment_audit import digest, linux_imports, native, within

ROOT=Path(__file__).resolve().parents[1]
STATIC_MODULES={'Xdzip.Settings','Xdzip.Native'}
OPTIONAL_NATIVE=('QtQuick.Controls.Windows','QtQuick.Controls.macOS','QtQuick.Controls.iOS','QtQuick.NativeStyle')
TLS_PLUGIN='plugins/tls/libqopensslbackend.so'
TLS_SYSTEM_PACKAGES=('libssl3t64','ca-certificates')
UNUSED_STYLES=('Fusion','Imagine','Material','Universal','FluentWinUI3','Windows','macOS','iOS')


def prune_qml(root):
    """Trim only a freshly copied runtime, before collecting native imports."""
    paths=list(root.rglob('*'))
    if root.is_symlink() or any(p.is_symlink() or not within(p,root) for p in paths):
        raise ValueError('QML deployment contains links or escaped paths')
    controls=root/'QtQuick/Controls'
    required={'QtQuick.Controls':'qtquickcontrols2plugin',
              'QtQuick.Controls.impl':'qtquickcontrols2implplugin',
              'QtQuick.Controls.Basic':'qtquickcontrols2basicstyleplugin',
              'QtQuick.Controls.Basic.impl':'qtquickcontrols2basicstyleimplplugin',
              'QtQuick.Templates':'qtquicktemplates2plugin'}
    if not controls.is_dir():raise ValueError('Basic Controls deployment missing')
    if any(p.is_dir() and p.name not in (*UNUSED_STYLES,'Basic','impl','designer') for p in controls.iterdir()):
        raise ValueError('Unknown Controls style requires deployment policy review')
    removals={controls/name for name in UNUSED_STYLES}
    removals.update(root/name for name in ('QtQuick/NativeStyle','QtQuick/Effects'))
    dialogs=root/'QtQuick/Dialogs/quickimpl/qml'
    if dialogs.is_dir():
        for path in dialogs.iterdir():
            if path.name.startswith('+') and path.name!='+Basic':
                if path.name not in ('+Fusion','+Imagine','+Material','+Universal'):
                    raise ValueError('Unknown Dialogs style selector requires review')
                removals.add(path)
    removals.update(p for p in paths if (p.name=='designer' and p.is_dir()) or p.suffix=='.qmltypes')
    def removed(path):return path in removals or any(parent in removals for parent in path.parents)
    def omitted(name):
        return name in ('QtQuick.NativeStyle','QtQuick.Effects') or any(
            name==f'QtQuick.Controls.{style}' or name.startswith(f'QtQuick.Controls.{style}.') for style in UNUSED_STYLES)
    found=set()
    for path in paths:
        if removed(path) or not path.is_file():continue
        if path.name=='qmldir':
            lines=[line.split('#',1)[0].split() for line in path.read_text(encoding='utf-8').splitlines()]
            modules=[line[1] for line in lines if len(line)==2 and line[0]=='module']
            if len(modules)!=1:raise ValueError('QML module declaration missing or ambiguous')
            if omitted(modules[0]):raise ValueError('Unused QML module remains outside its known path')
            plugin=required.get(modules[0])
            if plugin:
                declarations=[line[1:] if line and line[0]=='optional' else line for line in lines]
                if ['plugin',plugin] not in declarations or not (path.parent/('lib'+plugin+'.so')).is_file():
                    raise ValueError('Required Basic Controls plugin missing')
                found.add(modules[0])
            for line in lines:
                if line and line[0]=='default':line=line[1:]
                if len(line)>=2 and line[0] in ('import','depends') and omitted(line[1]):
                    raise ValueError('Retained QML module requires an omitted module')
        elif path.suffix=='.qml':
            content=re.sub(r'/\*.*?\*/|//[^\n]*','',path.read_text(encoding='utf-8'),flags=re.S)
            if any(omitted(name) for name in re.findall(r'^\s*import\s+([A-Za-z_][\w.]*)',content,re.M)):
                raise ValueError('Retained QML component requires an omitted module')
    if found!=set(required):raise ValueError('Required Basic Controls modules missing')
    records=[{'path':p.relative_to(root).as_posix(),'bytes':p.stat().st_size}
             for p in paths if p.is_file() and removed(p)]
    for path in sorted(removals,key=lambda p:len(p.parts)):
        if path.is_dir():shutil.rmtree(path)
        elif path.is_file():path.unlink()
    return records


def command(*args,env=None):
    result=subprocess.run(args,env=env,capture_output=True,text=True,timeout=60)
    if result.returncode:raise ValueError(f'{Path(args[0]).name} failed during deployment')
    return result.stdout


def qml_roots(entries,sdk):
    roots=set();omitted=[]
    for item in entries:
        if item.get('type')!='module':continue
        name=item['name']
        if name in STATIC_MODULES:continue
        if not item.get('path'):
            if name.startswith(OPTIONAL_NATIVE):omitted.append(name);continue
            raise ValueError('Unresolved QML module: '+name)
        path=Path(item['path']).resolve()
        if not within(path,sdk/'qml'):raise ValueError('QML dependency escapes the declared SDK')
        relative=path.relative_to((sdk/'qml').resolve())
        if not relative.parts:raise ValueError('QML module has no bounded directory')
        roots.add(relative.parts[0])
    if not {'QtQuick','QtQml'}<=roots:raise ValueError('Required Qt Quick/QML runtime modules missing')
    return sorted(roots),sorted(omitted)


def relative_rpath(binary,root):
    if not within(binary,root):raise ValueError('RPATH target outside output')
    return '$ORIGIN/'+os.path.relpath(root/'lib',binary.parent).replace('\\','/')


@functools.lru_cache(maxsize=None)
def system_package(path):
    candidates=[str(path)]
    if str(path).startswith('/usr/lib/'):candidates.append(str(path)[4:])
    for candidate in candidates:
        result=subprocess.run(['dpkg-query','-S',candidate],capture_output=True,text=True)
        if not result.returncode:
            name=result.stdout.splitlines()[0].split(': ',1)[0]
            if not re.fullmatch(r'[a-z0-9][a-z0-9+.-]*(?::amd64)?',name) or name.split(':')[0].endswith('-dev'):
                raise ValueError('Unbounded or development-only system dependency')
            return name
    raise ValueError('System runtime dependency has no Debian package owner: '+path.name)


def runtime_origin(path,sdk,output):
    if within(path,output):return 'artifact'
    if within(path,sdk):return 'sdk'
    if str(path).startswith(('/lib/','/lib64/','/usr/lib/','/usr/lib64/')) and not path.name.startswith('libQt'):
        return 'system'
    raise ValueError('Unexpected external runtime dependency: '+path.name)


def tls_requirements(sdk,system_root=Path('/')):
    plugin=sdk/TLS_PLUGIN
    if not plugin.is_file() or not within(plugin,sdk):
        raise ValueError('Required OpenSSL TLS backend missing from pinned Qt SDK')
    records=[]
    for name in TLS_SYSTEM_PACKAGES:
        fields=command('dpkg-query','-W','-f=${Status}\t${Version}\t${source:Package}\t${source:Version}',name).split('\t')
        if len(fields)!=4 or fields[0]!='install ok installed' or not all(fields[1:]):
            raise ValueError('Required TLS system package is not installed: '+name)
        records.append({'package':name,'version':fields[1],'source_package':fields[2],'source_version':fields[3],
                        'reason':'OpenSSL backend runtime loading' if name=='libssl3t64' else 'System HTTPS certificate trust store',
                        'evidence':'Ubuntu dpkg-query installed package and source identity'})
    bundle=system_root/'etc/ssl/certs/ca-certificates.crt'
    if not bundle.is_file() or not bundle.stat().st_size:
        raise ValueError('System HTTPS certificate trust store is missing or empty')
    # The OpenSSL backend can dlopen these SONAMEs, so ldd alone is insufficient.
    for name in ('libssl.so.3','libcrypto.so.3'):
        library=system_root/'usr/lib/x86_64-linux-gnu'/name
        if not library.is_file() or system_package(library.resolve()).split(':')[0]!='libssl3t64':
            raise ValueError('TLS runtime library has an unexpected system owner: '+name)
    return plugin,records


def relocate_cli_context(cli):
    """Relocate only the generated desktop CLI, never a standalone payload."""
    context=cli/'xdzip-cli-context.json'
    record=json.loads(context.read_text())
    if record!={'schema_version':1,'kind':'desktop','desktop_relative':'../xdzip',
                'worker_relative':'../xdzip-native-codec'}:
        raise ValueError('Desktop CLI build context does not match the shared worker layout')
    if (cli/'xdzip-native-codec').exists() or (cli/'xdzip-native-codec').is_symlink():
        raise ValueError('Desktop CLI must share the deployed codec worker')
    record['worker_relative']='../bin/xdzip-native-codec'
    context.write_text(json.dumps(record)+'\n')


def strip_runtime(root, files):
    """Strip only copied ELF files, retaining dynamic imports and relative RPATHs."""
    files=sorted(files)
    if root.is_symlink() or any(p.is_symlink() or not p.is_file() or not within(p,root) for p in files):
        raise ValueError('Symbol stripping requires files inside the generated runtime')
    version=command('strip','--version').splitlines()[0]
    def linkage(path):
        return [line.strip() for line in command('readelf','-d',str(path)).splitlines()
                if any(tag in line for tag in ('(NEEDED)','(RPATH)','(RUNPATH)'))]
    records=[]
    for path in files:
        imports=linkage(path);before=digest(path);size=path.stat().st_size
        command('strip','--strip-unneeded',str(path))
        if linkage(path)!=imports:raise ValueError('Symbol stripping changed runtime linkage')
        records.append({'path':path.relative_to(root).as_posix(),'input_sha256':before,
                        'artifact_sha256':digest(path),'before_bytes':size,'after_bytes':path.stat().st_size})
    return {'tool_version':version,'files':records}


def deploy(app,sdk,output,notices,*,strip_symbols=True,experimental_wayland=False):
    if sys.platform!='linux' or platform.machine()!='x86_64':raise ValueError('Deployment requires native Linux x86_64')
    app,sdk,output=app.resolve(),sdk.resolve(),output.resolve()
    if not within(output,ROOT/'build') and not within(output,ROOT/'dist'):
        raise ValueError('Generated application belongs under build/ or dist/')
    if sdk in {Path('/'),Path('/usr'),Path('/usr/local'),Path('/opt')}:raise ValueError('Explicit standalone Qt SDK prefix required')
    if output.exists():raise ValueError('Refusing to overwrite an existing application directory')
    if not app.is_file() or not native(app,'linux'):raise ValueError('Expected trusted native application')
    env=dict(os.environ,LD_LIBRARY_PATH=str(sdk/'lib'))
    if command(str(sdk/'bin/qmake'),'-query','QT_VERSION',env=env).strip()!='6.8.2':
        raise ValueError('Linux deployment requires the pinned Qt 6.8.2 SDK')
    tls_plugin,tls_packages=tls_requirements(sdk)
    scanner=sdk/'libexec/qmlimportscanner'
    entries=json.loads(command(str(scanner),'-rootPath',str(ROOT/'apps/desktop/ui'),'-importPath',str(sdk/'qml'),env=env))
    roots,omitted=qml_roots(entries,sdk)
    output.mkdir(parents=True)
    copied=[]
    def copy(source,dest):
        dest.parent.mkdir(parents=True,exist_ok=True)
        shutil.copy2(source,dest)
        copied.append({'source':'qt-sdk/'+source.relative_to(sdk).as_posix() if within(source,sdk) else 'product',
                       'path':dest.relative_to(output).as_posix()})
    copy(app,output/'bin/xdzip')
    shell = app.with_name('libxdzip-nautilus.so')
    if not shell.is_file() or shell.is_symlink():
        raise ValueError('Linux deployment requires the native Nautilus context menu extension')
    copy(shell,output/'lib/nautilus/libxdzip-nautilus.so')
    cli = app.parent/'cli'
    if not (cli/'xdzip').is_file():
        raise ValueError('Desktop build lacks its independent CLI')
    shutil.copytree(cli, output/'cli')
    relocate_cli_context(output/'cli')
    helper = app.with_name('xdzip-update-helper')
    if not helper.is_file() or helper.is_symlink() or not native(helper, 'linux'):
        raise ValueError('Expected standalone native update helper beside application')
    helper_imports=linux_imports(command('ldd',str(helper)))
    if any(location is None or runtime_origin(location,sdk,output)!='system' for _,location in helper_imports):
        raise ValueError('Update helper must not depend on the replaced Qt runtime')
    copy(helper,output/'bin/xdzip-update-helper')
    codec = app.with_name('xdzip-native-codec')
    if not codec.is_file() or codec.is_symlink() or not native(codec, 'linux'):
        raise ValueError('Expected isolated native codec worker beside application')
    copy(codec,output/'bin/xdzip-native-codec')
    preview = app.with_name('xdzip-image-preview')
    if not preview.is_file() or preview.is_symlink() or not native(preview, 'linux'):
        raise ValueError('Expected isolated image preview worker beside application')
    copy(preview,output/'bin/xdzip-image-preview')
    for name in roots:
        source=sdk/'qml'/name
        for item in source.rglob('*'):
            if not within(item,sdk):raise ValueError('QML SDK symlink escapes its root')
        shutil.copytree(source,output/'qml'/name,ignore=shutil.ignore_patterns('*.a','*.debug','*.prl'))
    removed_qml=prune_qml(output/'qml')
    # Wayland is opt-in for experimental desktop testing; the validated
    # standalone baseline remains X11.
    plugins=['platforms/libqxcb.so','platforms/libqoffscreen.so',
             'platformthemes/libqxdgdesktopportal.so']
    if experimental_wayland:
        plugins += ['platforms/libqwayland-generic.so',
                    'wayland-shell-integration/libxdg-shell.so',
                    'wayland-decoration-client/libadwaita.so']
    for name in plugins:
        source=sdk/'plugins'/name
        if not source.is_file() or not within(source,sdk):
            raise ValueError('Required platform plugin missing: '+name)
        copy(source,output/'plugins'/name)
    for group in ['imageformats','iconengines','platforminputcontexts','xcbglintegrations']:
        source=sdk/'plugins'/group
        if source.is_dir():shutil.copytree(source,output/'plugins'/group)
    copy(tls_plugin,output/TLS_PLUGIN)
    translations=output/'translations';translations.mkdir()
    for path in (sdk/'translations').glob('qtbase_*.qm'):copy(path,translations/path.name)
    if not (translations/'qtbase_zh_CN.qm').is_file():raise ValueError('System Chinese Qt translations missing')
    pending=[p for p in output.rglob('*') if p.is_file() and native(p,'linux')]
    inspected=set();packages=set(TLS_SYSTEM_PACKAGES);system_libraries={'libssl.so.3','libcrypto.so.3'}
    while pending:
        binary=pending.pop()
        if binary in inspected:continue
        inspected.add(binary)
        for name,source in linux_imports(command('ldd',str(binary),env=env)):
            if source is None or not source.is_file():raise ValueError('Unresolved runtime import: '+name)
            source=source.resolve()
            origin=runtime_origin(source,sdk,output)
            if origin=='artifact':
                # ICU and some SDK binaries use DT_RPATH=$ORIGIN, which can prefer
                # an already copied sibling over the staging SDK search path.
                if source not in inspected:pending.append(source)
                continue
            if origin=='sdk':
                if Path(name).name!=name:raise ValueError('Unsafe native import name')
                target=output/'lib'/name
                if target.exists():
                    # Never silently merge two different libraries with one loader name.
                    previous=next((c for c in copied if c['path']==target.relative_to(output).as_posix()),None)
                    if previous and previous['source']!='qt-sdk/'+source.relative_to(sdk).as_posix():
                        raise ValueError('Conflicting runtime library names')
                else:copy(source,target);pending.append(target)
            else:
                packages.add(system_package(source));system_libraries.add(name)
        command('patchelf','--set-rpath',relative_rpath(binary,output),str(binary))
        if command('patchelf','--print-rpath',str(binary)).strip()!=relative_rpath(binary,output):
            raise ValueError('Relocatable RPATH verification failed')
    stripped=strip_runtime(output,inspected) if strip_symbols else None
    (output/'bin/qt.conf').write_text('[Paths]\nPrefix=..\nLibraries=lib\nPlugins=plugins\nQmlImports=qml\nTranslations=translations\n')
    launcher=output/'xdzip'
    launcher.write_text('''#!/bin/sh
set -eu
xdzip_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
# Only the deployed runtime participates; users may replace these shared libraries.
export LD_LIBRARY_PATH="$xdzip_dir/lib"
export QT_PLUGIN_PATH="$xdzip_dir/plugins"
export QML_IMPORT_PATH="$xdzip_dir/qml"
export QML2_IMPORT_PATH="$xdzip_dir/qml"
export QT_QPA_PLATFORMTHEME="${QT_QPA_PLATFORMTHEME:-xdgdesktopportal}"
exec "$xdzip_dir/bin/xdzip" "$@"
''')
    launcher.chmod(0o755)
    shutil.copytree(notices,output/'share/notices')
    shutil.copy2(ROOT/'design/assets/brand/xdzip.png',output/'share/xdzip.png')
    shutil.copy2(ROOT/'apps/desktop/packaging/linux/README.md',output/'README.md')
    report={'schema_version':1,'baseline':'Ubuntu 24.04 x86_64, X11','qt':'6.8.2',
            'experimental_qt_wayland':experimental_wayland,
            'quick_style':'Basic','removed_qml':removed_qml,
            'symbol_stripping':stripped,
            'entry':'xdzip','executable':'bin/xdzip','qml_roots':roots,'optional_native_modules_omitted':omitted,
            'patched_elf_files':len(inspected),'copied_libraries':[x for x in copied if x['path'].startswith('lib/')],
            'system_packages':sorted(packages),'system_libraries':sorted(system_libraries),
            'system_runtime_requirements':tls_packages,
            'limits':['Relocatable runtime directory, not an installer or universal Linux compatibility claim.',
                      'Desktop IME/readers, physical GPU, Wayland, clean install/upgrade and full license attribution remain separate gates.']}
    # Bind original SDK bytes to final bytes after patchelf; filenames alone do
    # not establish provenance for libraries rewritten during deployment.
    origins = {c['path']:c['source'].removeprefix('qt-sdk/') for c in copied if c['source'].startswith('qt-sdk/')}
    for group in ['qml','plugins','translations']:
        for path in (output/group).rglob('*'):
            if path.is_file():origins[path.relative_to(output).as_posix()] = path.relative_to(output).as_posix()
    report['application_transform'] = {'source_sha256':digest(app),'artifact_sha256':digest(output/'bin/xdzip'),
        'kind':'relative RPATH rewrite by patchelf'+('; strip --strip-unneeded' if strip_symbols else ''),
        'tool_version':command('patchelf','--version').strip()}
    report['sdk_files'] = [{'path':path,'sdk_path':source,'sdk_sha256':digest(sdk/source),
                            'artifact_sha256':digest(output/path)} for path,source in sorted(origins.items())]
    (output/'share/deployment.json').write_text(json.dumps(report,indent=2)+'\n')
    return report


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--app',type=Path,required=True);parser.add_argument('--qt-prefix',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True);parser.add_argument('--notices',type=Path,required=True)
    parser.add_argument('--keep-symbols',action='store_true',help='Keep native symbol tables in a diagnostic deployment copy')
    parser.add_argument('--experimental-wayland',action='store_true',help='Include Qt Wayland plugins for an experimental desktop candidate')
    args=parser.parse_args()
    try:report=deploy(args.app,args.qt_prefix,args.output,args.notices,strip_symbols=not args.keep_symbols,experimental_wayland=args.experimental_wayland)
    except (ValueError,OSError,subprocess.SubprocessError) as error:raise SystemExit(str(error))
    print(f'Linux runtime directory: {report["patched_elf_files"]} relocated ELF files, {len(report["system_packages"])} OS packages')

if __name__=='__main__':main()
