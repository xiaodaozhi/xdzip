#!/usr/bin/env python3
"""Compile a per-user, non-default-taking installer from an audited Windows runtime."""
import argparse
import hashlib
import os
import json
from pathlib import Path
import re
import subprocess
from deployment_audit import digest, within
from installer_payload import verify_payload
from packaging_languages import packaging_catalogs, packaging_languages
from ui_languages import load_languages
from windows_arch import runtime_config_path

ROOT=Path(__file__).resolve().parents[1]
from association_types import WINDOWS_ICONS, windows_progid
EXTENSIONS=list(WINDOWS_ICONS)


MANIFEST_NAME='install-manifest.txt'
TRADITIONAL_MESSAGES = ROOT/'resources/windows-installer-zh-TW.json'
TRADITIONAL_MESSAGE_KEYS = {
    'ArchiveIncorrectPassword', 'ArchiveIsCorrupted', 'ArchiveUnsupportedFormat',
    'ButtonStopExtraction', 'DownloadingLabel2', 'ErrorDownloading', 'ErrorExtracting',
    'ErrorExtractionAborted', 'ErrorExtractionFailed', 'ExtractingLabel',
    'RetryCancelCancel', 'RetryCancelRetry', 'RetryCancelSelectAction',
    'SourceVerificationFailed', 'StatusDownloadFiles', 'StopExtraction',
    'VerificationFileHashIncorrect', 'VerificationFileNameIncorrect',
    'VerificationFileSizeIncorrect', 'VerificationFileTagIncorrect',
    'VerificationKeyNotFound', 'VerificationSignatureDoesntExist', 'VerificationSignatureInvalid',
}
TRADITIONAL_PARAMETERIZED = {
    'ErrorExtractionFailed', 'SourceVerificationFailed', 'VerificationKeyNotFound',
    'VerificationSignatureDoesntExist', 'VerificationSignatureInvalid',
}


def runtime_agreement(root, architecture='x86_64'):
    runtime=json.loads(runtime_config_path(ROOT, architecture).read_text())
    license_file=root/'share/notices/Microsoft-VC-runtime/license.rtf'
    notice=root/'share/notices/Windows-runtime-NOTICE.txt'
    source=ROOT/'apps/desktop/packaging/windows/Windows-runtime-NOTICE.txt'
    if not license_file.is_file() or digest(license_file)!=runtime['license_sha256']:
        raise ValueError('Installer requires the original pinned Microsoft runtime agreement')
    notice_bytes = source.read_bytes()
    if architecture == 'x86':
        notice_bytes = notice_bytes.replace(b'x64', b'x86')
    if not notice.is_file() or notice.read_bytes()!=b'\xef\xbb\xbf'+notice_bytes:
        raise ValueError('Installer requires the complete bilingual Windows runtime notice')
    return {'file':'share/notices/Microsoft-VC-runtime/license.rtf',
        'sha256':digest(license_file),'installer_acceptance_required':True,
        'notice_file':'share/notices/Windows-runtime-NOTICE.txt','notice_sha256':digest(notice)}


def payload_manifest(audit):
    entries=[]
    seen=set()
    for item in sorted(audit['files'],key=lambda f:f['path'].casefold()):
        path=item['path'].replace('/', '\\')
        parts=path.split('\\')
        if (not parts or any(not p or p in ('.','..') or p[-1] in '. ' for p in parts)
                or any(p.split('.')[0].casefold() in {'con','prn','aux','nul','clock$',*(f'com{i}' for i in range(1,10)),*(f'lpt{i}' for i in range(1,10))} for p in parts)
                or any(ord(c)<32 or c in '/:*?"<>|' for c in path)
                or len(path)>1024 or path.casefold() in seen
                or parts[0].casefold() in ('versions', MANIFEST_NAME)
                or parts[0].casefold().startswith('unins')
                or not re.fullmatch('[0-9a-f]{64}',item['sha256'])):
            raise ValueError('Unsafe or reserved installer payload path')
        seen.add(path.casefold())
        entries.append(item['sha256']+'\t'+path)
    text='xdzip-install-files-v1\n'+'\n'.join(entries)+'\n'
    if len(entries)>16384 or len(text.encode('utf-8'))>2097152:
        raise ValueError('Installer manifest exceeds bounded format')
    return text


def association_code(catalogs):
    code=(ROOT/'apps/desktop/packaging/windows/association-identity.iss').read_text(encoding='utf-8')
    def quote(value):
        return "'" + value.replace("'", "''") + "'"

    def description(locale):
        before, after = catalogs[locale]['Archive'].split('%1')
        return quote(before) + ' + Param + ' + quote(after)

    extended = '\n'.join(f"  if (Extended = '{language['id']}') and (Language = '{language['legacy']}') "
                         'then Language := Extended;'
                         for language in load_languages()['languages'] if language['legacy'] != language['id'])
    switch = '\n'.join(f"  if Language = '{locale}' then begin Result := {description(locale)}; exit; end;"
                       for locale in packaging_languages() if locale != 'en-US')
    return (code.replace('@EXTENDED_LANGUAGE@', extended).replace('@ASSOCIATION_DESCRIPTIONS@', switch)
            .replace('@ASSOCIATION_DESCRIPTION_EN@', description('en-US')))


def installer_language_sections(chinese, catalogs):
    files = {'en-US': 'compiler:Default.isl', 'zh-CN': str(chinese.resolve()),
             'zh-TW': str(chinese.with_name('ChineseTraditional.isl').resolve()),
             'ja-JP': 'compiler:Languages\\Japanese.isl',
             'ko-KR': 'compiler:Languages\\Korean.isl',
             'fr-FR': 'compiler:Languages\\French.isl',
             'de-DE': 'compiler:Languages\\German.isl',
             'es-ES': 'compiler:Languages\\Spanish.isl',
             'pt-BR': 'compiler:Languages\\BrazilianPortuguese.isl',
             'ru-RU': 'compiler:Languages\\Russian.isl'}
    names = {'en-US': 'english', 'zh-CN': 'chinesesimplified', 'zh-TW': 'chinesetraditional',
             'ja-JP': 'japanese', 'ko-KR': 'korean', 'fr-FR': 'french', 'de-DE': 'german',
             'es-ES': 'spanish', 'pt-BR': 'brazilianportuguese', 'ru-RU': 'russian'}
    traditional = json.loads(TRADITIONAL_MESSAGES.read_text(encoding='utf-8'))
    if not isinstance(traditional, dict) or set(traditional) != TRADITIONAL_MESSAGE_KEYS:
        raise ValueError('Traditional Chinese installer message overrides are incomplete')
    for key, value in traditional.items():
        expected = ['%1'] if key in TRADITIONAL_PARAMETERIZED else []
        if (not isinstance(value, str) or not value.strip() or any(ord(c) < 32 for c in value)
                or re.findall(r'%\d+', value) != expected):
            raise ValueError('Invalid Traditional Chinese installer message ' + key)
    languages, messages, custom = [], [], []
    for locale in packaging_languages():
        name, path, catalog = names[locale], files[locale], catalogs[locale]
        if any(char in path for char in '"\r\n'):
            raise ValueError('Installer language path contains an unsafe character')
        languages.append(f'Name: "{name}"; MessagesFile: "{path}"')
        messages.append(f'{name}.LicenseLabel3={catalog["LicenseLabel3"]}')
        if locale == 'zh-TW':
            messages.extend(f'{name}.{key}={traditional[key]}' for key in sorted(traditional))
        for key in ('IncompatibleSettings', 'UpdateAlreadyRunning', 'InvalidInstalledFiles',
                    'ModifiedInstalledFiles', 'InstalledFilesCleanupFailed', 'AddCliPath'):
            custom.append(f'{name}.{key}={catalog[key]}')
    return dict(LANGUAGES='\n'.join(languages), MESSAGES='\n'.join(messages), CUSTOM_MESSAGES='\n'.join(custom))


def render(payload,audit,output,chinese,qa=None,legacy=False,architecture='x86_64'):
    if audit['status']!='passed' or audit['platform']!='windows' or audit['mode']!='deployed' or audit['identity']['dirty']:
        raise ValueError('Installer requires clean deployed Windows audit')
    verify_payload(payload,audit)
    if not legacy:
        if not (payload/'xdzip-association.exe').is_file():
            raise ValueError('Installer payload lacks the association launcher')
        for icon in WINDOWS_ICONS.values():
            name = f'xdzip-{icon}.ico'
            source = ROOT/'design/assets/file-associations'/name
            delivered = payload/name
            if not delivered.is_file() or digest(delivered) != digest(source):
                raise ValueError(f'Installer payload lacks the verified {name} document icon')
    identity=audit['identity'];revision=identity['revision']
    if not re.fullmatch('[0-9a-f]{12}',revision):raise ValueError('Invalid revision')
    runtime=revision+'-'+digest(payload/'xdzip.exe')[:12]+('-qa'+qa if qa else '')
    manifest=payload_manifest(audit)
    runtime_dir=f'{{app}}\\versions\\{runtime}' if legacy else '{app}'
    manifest_path=output.with_suffix('.files').resolve()
    associations=[]
    if not legacy:
        # The helper can be discovered by the Open With UI; keep its displayed
        # application identity and direct invocation consistent with xdzip.
        associations += [
            # Keep an uninstall-log ownership record across historical rollback,
            # whose old executable cannot remove the newer command registration.
            'Root: HKCU; Subkey: "Software\\Classes\\AllFilesystemObjects\\shell\\xdzip"; ValueType: none; Flags: uninsdeletekey; Check: OwnShellCommandKey',
            'Root: HKCU; Subkey: "Software\\Classes\\CLSID\\{{54B70170-1072-49B5-9BD2-6DFB5ECBF1B1}"; ValueType: none; Flags: uninsdeletekey; Check: OwnShellCommandClassKey',
            'Root: HKCU; Subkey: "Software\\Classes\\xdzip.Archive"; ValueType: string; ValueName: "NoOpenWith"; AfterInstall: PreventSilentDefault(\'xdzip.Archive\')',
            'Root: HKCU; Subkey: "Software\\Classes\\Applications\\xdzip.exe"; ValueType: string; ValueName: "NoOpenWith"',
            'Root: HKCU; Subkey: "Software\\Classes\\Applications\\xdzip-association.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "xdzip"; Flags: uninsdeletekey',
            f'Root: HKCU; Subkey: "Software\\Classes\\Applications\\xdzip-association.exe\\DefaultIcon"; ValueType: string; ValueData: """{runtime_dir}\\xdzip-association.exe"",0"',
            f'Root: HKCU; Subkey: "Software\\Classes\\Applications\\xdzip-association.exe\\shell\\open\\command"; ValueType: string; ValueData: """{runtime_dir}\\xdzip-association.exe"" -- ""%1"""',
        ]
    for ext in EXTENSIONS:
        # Historical QA packages contain only the original ZIP document icon.
        progid = 'xdzip.Archive' if legacy else windows_progid(ext)
        if progid != 'xdzip.Archive':
            icon = WINDOWS_ICONS[ext]
            associations += [
                f'Root: HKCU; Subkey: "Software\\Classes\\{progid}"; ValueType: string; ValueData: "{{code:AssociationDescription|{ext.upper()}}}"; Flags: uninsdeletekey; AfterInstall: PreventSilentDefault(\'{progid}\')',
                f'Root: HKCU; Subkey: "Software\\Classes\\{progid}\\DefaultIcon"; ValueType: string; ValueData: """{runtime_dir}\\xdzip-{icon}.ico"",0"',
                f'Root: HKCU; Subkey: "Software\\Classes\\{progid}\\shell\\open\\command"; ValueType: string; ValueData: """{runtime_dir}\\xdzip-association.exe"" -- ""%1"""',
            ]
        if not legacy:
            # Retire only our old recommendations, never the legacy command or
            # any other application's candidate/default. Existing choices work.
            associations += [
                f'Root: HKCU; Subkey: "Software\\Classes\\.{ext}\\OpenWithProgids"; ValueType: none; ValueName: "xdzip.Archive"; Flags: deletevalue',
                f'Root: HKCU; Subkey: "Software\\Classes\\Applications\\xdzip.exe\\SupportedTypes"; ValueType: none; ValueName: ".{ext}"; Flags: deletevalue',
            ]
        application = 'xdzip.exe' if legacy else 'xdzip-association.exe'
        associations += [f'Root: HKCU; Subkey: "Software\\Classes\\.{ext}\\OpenWithProgids"; ValueType: string; ValueName: "{progid}"; Flags: uninsdeletevalue',
            f'Root: HKCU; Subkey: "Software\\Classes\\Applications\\{application}\\SupportedTypes"; ValueType: string; ValueName: ".{ext}"',
            f'Root: HKCU; Subkey: "Software\\xdzip\\Capabilities\\FileAssociations"; ValueType: string; ValueName: ".{ext}"; ValueData: "{progid}"']
    catalogs = packaging_catalogs()
    language_sections = installer_language_sections(chinese, catalogs)
    values={'VERSION':identity['version'],'OUTPUT':str(output.parent.resolve()),'FILENAME':output.stem,
        'FILEVERSION':json.loads((ROOT/'VERSION.json').read_text(encoding='utf-8'))['version']+'.'+str(identity['build']),
        'APPICON':str((ROOT/'design/assets/brand/xdzip.ico').resolve()),'PAYLOAD':str(payload.resolve()),
        'RUNTIME_DIR':runtime_dir,'ASSOCIATIONS':'\n'.join(associations),
        'INSTALL_ID': ('793ADCE3-4C58-4A12-BD48-C81015F1F7E2' if architecture == 'x86'
                       else '56DF0D26-2B26-40C4-9E85-FF0F8C8937CA'),
        'INSTALL_DIRECTORY': 'xdzip-x86' if architecture == 'x86' else 'xdzip',
        'INSTALL_KEY': 'InstallX86' if architecture == 'x86' else 'Install',
        'SHORTCUT_NAME': 'xdzip (x86)' if architecture == 'x86' else 'xdzip',
        'ARCHITECTURE_DIRECTIVES': ('ArchitecturesAllowed=x86compatible' if architecture == 'x86'
                                    else 'ArchitecturesAllowed=x64compatible\nArchitecturesInstallIn64BitMode=x64compatible'),
        'OTHER_INSTALL_KEY': 'Install' if architecture == 'x86' else 'InstallX86',
        'ASSOCIATION_CODE':'' if legacy else association_code(catalogs),
        'MANIFEST_FILES':'' if legacy else (f'Source: "{manifest_path}"; DestName: "xdzip-package-files.txt"; Flags: dontcopy\n'
            f'Source: "{manifest_path}"; DestDir: "{{app}}"; DestName: "{MANIFEST_NAME}"; Flags: ignoreversion'),
        'CLEANUP_CODE':'' if legacy else (ROOT/'apps/desktop/packaging/windows/installed-files.iss').read_text(encoding='utf-8'),
        'SHELL_HOOKS':'' if legacy else ('[Run]\n'
            'Filename: "{app}\\xdzip.exe"; Parameters: "--sync-shell-integration"; Flags: runhidden waituntilterminated\n\n'
            '[UninstallRun]\n'
            'Filename: "{app}\\xdzip.exe"; Parameters: "--uninstall-shell-integration"; Flags: runhidden waituntilterminated; RunOnceId: "xdzip-shell-remove"')}
    text=(ROOT/'apps/desktop/packaging/windows/installer.iss.in').read_text(encoding='utf-8')
    for name,value in values.items():
        if name not in ('ASSOCIATIONS','ASSOCIATION_CODE','MANIFEST_FILES','CLEANUP_CODE','SHELL_HOOKS','ARCHITECTURE_DIRECTIVES') and any(c in value for c in ['"','\r','\n']):raise ValueError('Unsafe installer substitution')
        text=text.replace('@'+name+'@',value)
    for name, value in language_sections.items():
        text = text.replace('@' + name + '@', value)
    if architecture == 'x86':
        # Keep the 32-bit installation independent of the shared Explorer and
        # file association registrations of the x64 package.
        text = '\n'.join(line for line in text.splitlines()
                         if not line.startswith(('Root: HKCU; Subkey: "Software\\Classes',
                                                 'Root: HKCU; Subkey: "Software\\RegisteredApplications',
                                                 'Root: HKCU; Subkey: "Software\\xdzip\\Capabilities',
                                                 'Filename: "{app}\\xdzip.exe"; Parameters: "--sync-shell-integration',
                                                 'Filename: "{app}\\xdzip.exe"; Parameters: "--uninstall-shell-integration'))) + '\n'
    return text,{'runtime_id':runtime,'identity':identity,'executable_sha256':digest(payload/'xdzip.exe'),'qa_fixture':qa is not None or legacy,'layout':'legacy-qa' if legacy else 'flat',
        'executable_relative_path':('versions/'+runtime+'/' if legacy else '')+'xdzip.exe',
        'payload_manifest_sha256':hashlib.sha256(manifest.encode('utf-8')).hexdigest()}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root',type=Path,required=True);parser.add_argument('--audit',type=Path,required=True)
    parser.add_argument('--iscc',type=Path,required=True);parser.add_argument('--chinese',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True);parser.add_argument('--report',type=Path,required=True)
    parser.add_argument('--qa-variant',choices=['1','2'])
    parser.add_argument('--architecture', choices=['x86_64','x86'], default='x86_64')
    parser.add_argument('--qa-legacy-layout',action='store_true',help='CI-only historical layout fixture, never a product package')
    args=parser.parse_args()
    if args.qa_legacy_layout and os.environ.get('CI')!='true':parser.error('Legacy layout is restricted to disposable CI fixtures')
    if not within(args.output,ROOT/'build'):parser.error('Installer belongs under build/')
    audit=json.loads(args.audit.read_text(encoding='utf-8'))
    toolchain=json.loads((ROOT/'scripts/installer-toolchain.json').read_text())['inno_setup']
    for item in toolchain['translations']:
        path = args.chinese.with_name(item['file'])
        if not path.is_file() or digest(path) != item['sha256']:
            raise ValueError('Installer requires the pinned language resource ' + item['file'])
    notice_records=[]
    for item in toolchain['materials']:
        if item['file'] == 'ChineseSimplified.isl':continue
        path=args.root/'share/notices'/item['file']
        if not path.is_file() or digest(path)!=item['sha256']:
            raise ValueError('Installer payload lacks exact upstream engine notices')
        notice_records.append({'file':'share/notices/'+item['file'],'sha256':item['sha256'],'source':item['url']})
    credits=args.root/'share/notices/Installer-CREDITS.txt'
    if not credits.is_file() or 'RemObjects Pascal Script (https://www.remobjects.com/ps)' not in credits.read_text(encoding='utf-8'):
        raise ValueError('Installer payload lacks Pascal Script documentation acknowledgement')
    if args.architecture == 'x86':
        from windows_arch import pe_architecture
        if args.qa_legacy_layout or pe_architecture(args.root/'xdzip.exe') != 'x86':
            raise ValueError('Expected the current Windows x86 installation layout and executable')
    agreement=runtime_agreement(args.root, args.architecture)
    text,result=render(args.root,audit,args.output,args.chinese,args.qa_variant,args.qa_legacy_layout,args.architecture)
    args.output.parent.mkdir(parents=True,exist_ok=True);source=args.output.with_suffix('.iss')
    args.output.with_suffix('.files').write_bytes(payload_manifest(audit).encode('utf-8'))
    source.write_text(text,encoding='utf-8-sig')
    subprocess.run([str(args.iscc),str(source)],check=True)
    result.update(file=args.output.name,sha256=digest(args.output),compiler='Inno Setup 6.7.3',scope='current user',signed=False)
    result.update(compiler_source_commit=toolchain['source_commit'],compiler_package_sha256=toolchain['sha256'],
                  engine_notice_files=notice_records,pascal_script_acknowledgement={'file':'share/notices/Installer-CREDITS.txt','sha256':digest(credits)})
    result['microsoft_runtime_agreement']=agreement
    args.report.write_text(json.dumps(result,indent=2)+'\n')
    print('Windows current-user installer compiled, defaults preserved')

if __name__=='__main__':main()
