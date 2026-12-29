"""Strict same-path Intel test inputs from one successful compile job."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import tarfile
import tempfile

import release_handoff as release
from release_protocol import sha256

ROOT = release.ROOT
BUILD = ROOT / 'build'
DESKTOP = BUILD / 'desktop'
STORE = BUILD / 'intel-checkpoint'
ARCHIVE = STORE / 'desktop.tar.gz'
RECEIPT = STORE / 'checkpoint.json'


def key(value):
    return hashlib.sha256(str(value).encode()).hexdigest()


def sdk_files(qt):
    # Hash installed runtime and development inputs, not mtimes or generated Python caches.
    state = hashlib.sha256()
    for folder in ('lib', 'plugins', 'qml', 'include'):
        for path in sorted((qt/folder).rglob('*')):
            if '__pycache__' in path.parts or not (path.is_file() or path.is_symlink()):
                continue
            value = ['link', os.readlink(path)] if path.is_symlink() else ['file', sha256(path)]
            state.update(json.dumps([path.relative_to(qt).as_posix(), value]).encode())
    return state.hexdigest()


def toolchain():
    if (platform.system(), platform.machine(), os.environ.get('RUNNER_ARCH')) != ('Darwin', 'x86_64', 'X64'):
        raise ValueError('Intel checkpoint requires native Intel macOS')
    temp = Path(os.environ['RUNNER_TEMP']).resolve()
    qt = temp / 'Qt/6.8.2/macos'
    prepared = json.loads((BUILD/'review/prepare.json').read_bytes())
    if prepared['status'] != 'passed' or prepared['qt_sdk']['prefix_key'] != key(qt):
        raise ValueError('Expected freshly prepared Qt SDK')

    def query(*cmd):
        return subprocess.check_output(cmd, text=True).strip()

    compiler = query('xcrun', '--find', 'clang++')
    sparkle = BUILD/'toolchain/Sparkle/2.10.0-xdzip-proxy.2/Sparkle.framework/Sparkle'
    return dict(qt=prepared['qt_sdk'], qt_files=sdk_files(qt), sparkle=sha256(sparkle), python=sha256(temp/'desktop-tools/bin/python'),
                clang=sha256(compiler), compiler=key(compiler), sdk=key(query('xcrun', '--show-sdk-path')),
                sdk_build=query('xcrun', '--show-sdk-build-version'), xcode=query('xcodebuild', '-version'),
                os_build=query('sw_vers', '-buildVersion'), cmake=query('cmake', '--version'),
                rust=query('rustc', '-vV'), ninja=query('ninja', '--version'), temp=key(temp))


def identity():
    env = os.environ
    source = release.identity('macos-intel')
    if (source['revision'] != env['CHECKPOINT_REVISION'] or env['CHECKPOINT_KIND'] not in ('candidate', 'formal')
            or not env['GITHUB_REF'].startswith('refs/heads/') or not re.fullmatch('[0-9a-f]{40}', env['GITHUB_SHA'])):
        raise ValueError('Invalid frozen checkpoint identity')
    return dict(schema=1, source=source, ref=env['GITHUB_REF'], dispatch=env['GITHUB_SHA'],
                kind=env['CHECKPOINT_KIND'], tag=env['CHECKPOINT_TAG'], workspace=key(ROOT.resolve()),
                dependency_mode=env['XDZIP_DEPENDENCY_MODE'], tools=toolchain())


def validate_build(directory, context):
    tools = context['tools']
    build = json.loads((directory/'desktop-build.json').read_bytes())
    if (build['status'], build['platform'], build['configuration'], build['macos_handler_rank'],
            build['qt_sdk']) != ('passed', 'macos', 'Release', 'Alternate', tools['qt']):
        raise ValueError('Wrong Intel build configuration')
    if build['source'] != dict(revision=context['source']['revision'], dirty=False, fingerprint=key('')):
        raise ValueError('Unclean or mismatched desktop build')
    cache = (directory/'CMakeCache.txt').read_text(encoding='utf-8').splitlines()
    for expected in ['CMAKE_BUILD_TYPE:STRING=Release', 'CMAKE_OSX_ARCHITECTURES:STRING=x86_64',
                     'CMAKE_HOME_DIRECTORY:INTERNAL=' + ROOT.as_posix()]:
        if expected not in cache:
            raise ValueError('Incompatible Intel CMake cache')
    for field, path in [('product_sha256', 'apps/desktop/xdzip.app/Contents/MacOS/xdzip'),
                        ('cmake_cache_sha256', 'CMakeCache.txt'),
                        ('font_manifest_sha256', 'generated/fonts/manifest.json')]:
        if sha256(directory/path) != build[field]:
            raise ValueError('Changed Intel build input ' + field)
    if (directory/'desktop-test.json').exists() or not (directory/'apps/desktop/xdzip-browser-tests').is_file():
        raise ValueError('Expected untested desktop and browser inputs')


def selected(path):
    # CTest needs directory structure, generated scripts, fixtures and test binaries.
    # Do not transfer Ninja state, build intermediates or a previous test result.
    if path.is_absolute() or '..' in path.parts or not path.parts:
        return False
    # bridge-probe links its Rust library into the executable. Cargo's
    # build tree contains cxxbridge source symlinks and isn't a test input.
    if path.parts[:3] == ('tools', 'bridge-probe', 'cargo'):
        return False
    if path.name == 'CTestTestfile.cmake':
        return True
    if path.parts[0] not in ('apps', 'tools', 'cli', 'generated', 'qml', 'desktop-build.json', 'CMakeCache.txt'):
        return False
    if set(path.parts) & {'CMakeFiles', 'Testing', '.ninja_deps', '.ninja_log', 'build.ninja',
                          'cmake_install.cmake', 'desktop-test.json'}:
        return False
    if path.parts[:2] == ('cli', 'target'):
        return False
    if 'rust' in path.parts:
        return path.parts == ('apps', 'desktop', 'rust', 'x86_64-apple-darwin', 'release', 'libxdzip_qt_bridge.a')
    return path.suffix not in ('.o', '.obj', '.a') or path.name == 'libxdzip_qt_bridge.a'


def test_plan():
    plan = json.loads(subprocess.check_output(['ctest', '--test-dir', DESKTOP, '--show-only=json-v1']))
    tests = plan['tests']
    browser, = [test for test in tests if test['name'] == 'qt_zip_browser']
    if not any(p['name'] == 'TIMEOUT' and p['value'] == 900 for p in browser['properties']):
        raise ValueError('Unexpected Intel browser deadline')
    if any(not test.get('command') for test in tests):
        raise ValueError('Unresolved CTest executable')
    return dict(names=[test['name'] for test in tests], digest=key(json.dumps(tests, sort_keys=True)))


def pack():
    context = identity()
    validate_build(DESKTOP, context)
    plan = test_plan()
    STORE.mkdir(exist_ok=False)
    with tarfile.open(ARCHIVE, 'w:gz', compresslevel=1, dereference=True) as writer:
        for directory, children, files in os.walk(DESKTOP):
            base = Path(directory)
            children[:] = [child for child in children if selected((base/child).relative_to(DESKTOP))
                           or child == 'rust' or 'rust' in base.relative_to(DESKTOP).parts]
            for path in [base/name for name in children + files]:
                name = path.relative_to(DESKTOP)
                if not selected(name):
                    continue
                if path.is_symlink() or not (path.is_file() or path.is_dir()):
                    raise ValueError('Unsupported checkpoint entry ' + str(name))
                writer.add(path, arcname=name.as_posix(), recursive=False)
    attempt = int(os.environ['GITHUB_RUN_ATTEMPT'])
    RECEIPT.write_text(json.dumps(dict(context=context, plan=plan, attempt=attempt, sha256=sha256(ARCHIVE),
                                       bytes=ARCHIVE.stat().st_size), sort_keys=True), encoding='utf-8')
    with open(os.environ['GITHUB_OUTPUT'], 'a', encoding='utf-8') as output:
        print('receipt=' + sha256(RECEIPT), file=output)
        print('attempt=' + str(attempt), file=output)
    print('Intel compile checkpoint bytes', ARCHIVE.stat().st_size, 'sha256', sha256(ARCHIVE))


def restore():
    env = os.environ
    if (not re.fullmatch('[1-9][0-9]*', env['CHECKPOINT_ID'])
            or not re.fullmatch(r'(sha256:)?[a-f0-9]{64}', env['CHECKPOINT_DIGEST'])
            or sha256(RECEIPT) != env['CHECKPOINT_RECEIPT']):
        raise ValueError('Unbound Intel checkpoint')
    record = json.loads(RECEIPT.read_bytes())
    attempt = record['attempt']
    if (type(attempt) is not int or not 1 <= attempt <= int(env['GITHUB_RUN_ATTEMPT'])
            or str(attempt) != env['CHECKPOINT_ATTEMPT'] or record['context'] != identity()
            or ARCHIVE.stat().st_size != record['bytes'] or sha256(ARCHIVE) != record['sha256']):
        raise ValueError('Intel checkpoint producer, environment or archive changed')
    if DESKTOP.exists() or DESKTOP.is_symlink():
        raise ValueError('Restore requires an empty destination')
    with tempfile.TemporaryDirectory(dir=BUILD) as staging:
        tree = Path(staging)/'tree'
        seen = set()
        with tarfile.open(ARCHIVE, 'r:gz') as reader:
            for item in reader:
                if (not (item.isfile() or item.isdir()) or not selected(Path(item.name))
                        or item.name.casefold() in seen):
                    raise ValueError('Unexpected checkpoint member')
                seen.add(item.name.casefold())
                reader.extract(item, tree, filter='data')
        validate_build(tree, record['context'])
        tree.rename(DESKTOP)
    if test_plan() != record['plan']:
        raise ValueError('Restored CTest plan differs from the compile job')
    audit = dict(record, artifact_digest=env['CHECKPOINT_DIGEST'], artifact_id=env['CHECKPOINT_ID'],
                 consumed_attempt=int(env['GITHUB_RUN_ATTEMPT']),
                 desktop_compile='restored')
    (BUILD/'review/intel-restore.json').write_text(json.dumps(audit, indent=2), encoding='utf-8')
    print('Restored Intel desktop without recompiling', env['CHECKPOINT_ID'], record['sha256'],
          'producer attempt', attempt, 'tests', len(record['plan']['names']))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['pack', 'restore'])
    (pack if parser.parse_args().action == 'pack' else restore)()
