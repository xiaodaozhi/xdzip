#!/usr/bin/env python3
"""Compile actual previous/current preferences sources, then round-trip an owned profile."""
import argparse
import configparser
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from deployment_audit import digest, within
from ui_languages import load_languages

ROOT = Path(__file__).resolve().parents[1]
BASELINE = '4cf0f8ca44bac3c0deaadbdaf5594504c5a6afa6'
SOURCES = {
    'UiPreferences.cpp': 'b1f8a14a82d4a29ecf23a35ebf92a7f7f2d2c8279a6c46c1d617ec6107578a0b',
    'UiPreferences.h': '445035a7d5b6aa4751ba533100616c3db3267269487663be512e2b77984a0972',
    'UiText.h': '637ba60110ab539103d807b158a76cfa79a73ba07bc3d40d8cb1b2fdc96208d3',
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--qt-prefix', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    if not within(output, ROOT/'build') or output.exists():
        parser.error('Use a new build/ output directory')
    previous = output/'previous'
    previous.mkdir(parents=True)
    for name, expected in SOURCES.items():
        data = (ROOT/'apps/desktop/tests/preferences-compat/previous'/name).read_bytes()
        if hashlib.sha256(data).hexdigest() != expected:
            raise ValueError('Previous revision source checksum mismatch')
        (previous/name).write_bytes(data)
    build = output/'compiled'
    generated = output/'generated'
    log = output/'compile.log'
    with log.open('w') as stream:
        for command in [
            [sys.executable, str(ROOT/'scripts/ui_languages.py'), '--cpp',
             str(generated/'UiLanguageData.h')],
            ['cmake', '-S', str(ROOT/'apps/desktop/tests/preferences-compat'), '-B', str(build), '-G', 'Ninja',
             '-DCMAKE_BUILD_TYPE=Release', '-DCMAKE_PREFIX_PATH='+str(args.qt_prefix.resolve()),
             '-Dlanguage_INCLUDE_DIR='+generated.as_posix(),
             '-Dprevious_SOURCE='+previous.as_posix(), '-Dcurrent_SOURCE='+(ROOT/'apps/desktop').as_posix()],
            ['cmake', '--build', str(build), '--parallel', '3'],
        ]:
            try:
                subprocess.run(command, stdout=stream, stderr=stream, check=True)
            except subprocess.CalledProcessError:
                stream.flush()
                detail = '\n'.join(log.read_text().splitlines()[-30:])
                print(detail.replace(str(ROOT), '<workspace>').replace(str(args.qt_prefix.resolve()), '<qt-sdk>'))
                raise SystemExit('Settings compatibility compilation failed; see compile.log')
    profile = output/'settings.ini'
    environment = dict(os.environ, XDZIP_SETTINGS_PATH=str(profile), QT_QPA_PLATFORM='offscreen')
    suffix = '.exe' if os.name == 'nt' else ''
    def invoke(revision, *arguments):
        command = [str(build/('preferences-'+revision+suffix)), *arguments]
        return json.loads(subprocess.check_output(command, env=environment, text=True))
    dark = invoke('previous', '--write-dark')
    if not dark['saved'] or invoke('current') != dict(dark, saved=False):
        raise ValueError('Previous profile was not restored by current code')
    light = invoke('current', '--write-light')
    if not light['saved'] or invoke('previous') != dict(light, saved=False):
        raise ValueError('Same-schema profile cannot be read after rollback')
    expanded = []
    for language in load_languages()['languages']:
        locale, legacy = language['id'], language['legacy']
        if locale == legacy or not (ROOT/'resources/i18n'/f'{locale}.json').is_file():
            continue
        selected = invoke('current', '--write-language', locale)
        original = profile.read_bytes()
        ini = configparser.ConfigParser()
        ini.read_string(original.decode('utf-8'), source='settings.ini')
        if not selected['saved'] or dict(ini['locale']) != {'language': legacy, 'extendedlanguage': locale}:
            raise ValueError(f'Language and legacy fallback were not saved together for {locale}')
        if invoke('previous') != dict(light, language=legacy, saved=False):
            raise ValueError(f'Rollback changed unrelated preferences or lost the fallback for {locale}')
        if profile.read_bytes() != original or invoke('current') != dict(light, language=locale, saved=False):
            raise ValueError(f'Language selection was not restored after reopening the current version for {locale}')
        expanded.append(locale)
    if not invoke('current', '--write-language', 'auto')['saved'] or b'extendedLanguage=' in profile.read_bytes():
        raise ValueError('Returning to automatic language did not clear the dedicated key')
    if not invoke('previous', '--write-dark')['saved'] or invoke('current')['theme'] != 'dark':
        raise ValueError('Round-trip profile could not be saved after rollback')
    if invoke('current', '--read-accent')['accent'] != 'blue':
        raise ValueError('A legacy profile did not load the default accent')
    unchanged = profile.read_bytes()
    if invoke('current', '--write-accent', 'invalid')['saved'] or profile.read_bytes() != unchanged:
        raise ValueError('An unsupported accent was written')
    if not invoke('current', '--write-accent', 'violet')['saved']:
        raise ValueError('The accent was not saved')
    reopened = invoke('current', '--read-accent')
    if reopened['accent'] != 'violet' or reopened['theme'] != 'dark':
        raise ValueError('The restarted preferences did not restore both appearance choices')
    if invoke('previous') != dict(dark, saved=False):
        raise ValueError('The legacy reader could not load the profile with an accent')
    if not invoke('current', '--write-light')['saved'] or invoke('current', '--read-accent')['accent'] != 'violet':
        raise ValueError('Saving other settings discarded the accent')
    contents = profile.read_bytes().replace(b'accentPreset=violet', b'accentPreset=future')
    profile.write_bytes(contents)
    if invoke('current', '--read-accent')['accent'] != 'blue' or profile.read_bytes() != contents:
        raise ValueError('An unknown stored accent did not fall back without changing the profile')
    if not invoke('current', '--write-accent', 'teal')['saved'] or invoke('current', '--read-accent')['accent'] != 'teal':
        raise ValueError('A valid accent could not replace an unknown stored accent')
    future = b'[General]\nschemaVersion=2\n[future]\nkeep=owned-canary\n'
    profile.write_bytes(future)
    if invoke('current', '--write-light')['saved'] or profile.read_bytes() != future:
        raise ValueError('Future profile schema was downgraded')
    report = {'status': 'passed', 'previous_revision': BASELINE,
              'current_revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
              'executables': {r: digest(build/('preferences-'+r+suffix)) for r in ['previous', 'current']},
              'extended_languages': expanded,
              'cases': ['previous-save-current-read', 'current-save-previous-read',
                        'extended-language-rollback-and-reopen', 'automatic-language-clears-override',
                        'rollback-save-current-read', 'future-schema-write-refused',
                        'accent-default-restart-and-legacy-reader', 'accent-preserved-by-other-settings',
                        'invalid-accent-rejected-and-unknown-accent-falls-back'],
              'limits': 'Two real source revisions of the settings component, same Qt SDK and schema 1. Not two complete historical installers or a schema-2 migration.'}
    (output/'settings-compat.json').write_text(json.dumps(report, indent=2)+'\n')
    print('Previous/current settings binaries passed profile round-trip and future-schema refusal')


if __name__ == '__main__':
    main()
