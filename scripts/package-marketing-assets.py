#!/usr/bin/env python3
"""Package a checked, platform-specific marketing export without modifying its contents."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
PLATFORMS = ('windows', 'macos', 'linux')
BRANDING = (
    'app-icon-71.png', 'app-icon-150.png', 'app-icon-300.png', 'avatar-512.png', 'avatar-1024.png',
    'poster-720x1080.png', 'poster-1440x2160.png', 'box-art-1080.png', 'box-art-2160.png', 'hero-1920x1080.png',
)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def required_materials(platform):
    if platform not in PLATFORMS:
        raise ValueError('Unsupported platform')
    languages = json.loads((ROOT / 'resources/ui-languages.json').read_bytes())['languages']
    scenes = json.loads((ROOT / 'specs/marketing/windows-store.json').read_bytes())['publication_scenes']
    copy = ['copyright.txt', 'description.txt', 'features.txt', 'keywords.txt', 'scenes.json', 'short-description.txt',
            'release-notes.txt' if platform == 'windows' else 'fields.json']
    assets = {'snap-store/featured-banner.png'} if platform == 'linux' else set()
    for language in languages:
        prefix = language['id']
        assets.update(f'{prefix}/branding/{name}' for name in BRANDING)
        assets.update(f'{prefix}/text/{name}' for name in copy)
        assets.update(f'{prefix}/screenshots/{scene}.png' for scene in scenes)
        for folder in ('backgrounds', 'feature-illustrations', 'promotional'):
            assets.update(f'{prefix}/{folder}/{scene}-1920x1080.png' for scene in scenes)
    return assets


def require_complete(files, platform):
    missing = sorted(required_materials(platform) - files.keys())
    if missing:
        raise ValueError(f'Incomplete {platform} marketing export ({len(missing)} paths missing): '
                         + ', '.join(missing[:5]))


def is_support_artwork(name):
    parts = name.split('/')
    return name == 'snap-store/featured-banner.png' or (
        len(parts) == 3 and parts[1] in ('backgrounds', 'branding', 'feature-illustrations') and name.endswith('.png'))


def export_files(directory, platform):
    directory = directory.resolve(strict=True)
    if not directory.is_dir():
        raise ValueError('Input must be a generated export directory')
    sums_path = directory / 'SHA256SUMS.txt'
    manifest_path = directory / 'manifest.json'
    if sums_path.is_symlink() or manifest_path.is_symlink():
        raise ValueError('Export metadata cannot be symlinks')
    sums = sums_path.read_bytes()
    expected = {}
    for line in sums.decode('utf-8').splitlines():
        match = re.fullmatch(r'([0-9a-f]{64})  (.+)', line)
        if not match:
            raise ValueError('Invalid SHA256SUMS.txt entry')
        sha, name = match.groups()
        relative = PurePosixPath(name)
        if (relative.is_absolute() or '\\' in name or relative.as_posix() != name
                or any(part in ('', '.', '..') for part in relative.parts)
                or name in expected or name == 'SHA256SUMS.txt'):
            raise ValueError('Invalid or duplicate export path')
        expected[name] = sha
    if 'manifest.json' not in expected:
        raise ValueError('Manifest must be covered by SHA256SUMS.txt')
    files = {}
    for file in directory.rglob('*'):
        if file.is_symlink():
            raise ValueError('Export cannot contain symlinks')
        if file.is_file():
            name = file.relative_to(directory).as_posix()
            if name != 'SHA256SUMS.txt':
                files[name] = file
        elif not file.is_dir():
            raise ValueError('Export contains an unsupported file type')
    if set(files) != set(expected):
        raise ValueError('Export files do not match SHA256SUMS.txt')
    data = {}
    for name, file in sorted(files.items()):
        content = file.read_bytes()
        if digest(content) != expected[name]:
            raise ValueError(f'Export digest differs: {name}')
        if name.lower().endswith('.png') and (len(content) < 24 or content[:8] != b'\x89PNG\r\n\x1a\n'
                                               or content[12:16] != b'IHDR'):
            raise ValueError(f'Invalid PNG header: {name}')
        data[name] = content
    data['SHA256SUMS.txt'] = sums
    manifest = json.loads(data['manifest.json'])
    # Older verified Windows capture exports carry an MSIX identity, not a platform field.
    source_platform = manifest.get('platform')
    if source_platform is None and 'msix_version' in manifest and 'baseline' in manifest:
        source_platform = 'windows'
    if manifest.get('schema_version') != 1 or source_platform != platform:
        raise ValueError('Export manifest has the wrong platform or schema')
    assets = manifest.get('assets', manifest.get('files'))
    if not isinstance(assets, list):
        raise ValueError('Export manifest has no file inventory')
    listed = {}
    for entry in assets:
        name = entry.get('file')
        if not isinstance(name, str) or name in listed or name not in data:
            raise ValueError('Invalid manifest file entry')
        if entry.get('sha256') != digest(data[name]) or entry.get('bytes') != len(data[name]):
            raise ValueError(f'Manifest file differs: {name}')
        listed[name] = entry
    if set(listed) != set(expected) - {'manifest.json'}:
        raise ValueError('Manifest and checksums describe different files')
    if not any(name.lower().endswith('.png') for name in listed):
        raise ValueError('Export has no PNG artwork')
    captured = manifest.get('captured_languages', [])
    if not isinstance(captured, list):
        raise ValueError('Invalid captured languages')
    if manifest.get('status') == 'backgrounds-only' and captured:
        raise ValueError('Background-only export cannot claim captured languages')
    return data, manifest, bool(captured)


def prepare(directory, artwork, platform, output):
    """Add verified supporting artwork to a reviewed capture export in a new directory."""
    data, manifest, _ = export_files(directory, platform)
    extra, extra_manifest, _ = export_files(artwork, platform)
    manifest_field = 'assets' if 'assets' in manifest else 'files'
    candidates = extra_manifest.get('assets', extra_manifest.get('files'))
    added = []
    for item in candidates:
        name = item['file']
        if not is_support_artwork(name):
            continue
        if name in data:
            if data[name] != extra[name]:
                raise ValueError(f'Reviewed supporting artwork differs: {name}')
            continue
        data[name] = extra[name]
        added.append(item)
    require_complete(data, platform)
    if added:
        manifest[manifest_field].extend(added)
        manifest['support_artwork'] = {'manifest_sha256': digest(extra['manifest.json']),
                                       'files': sorted(item['file'] for item in added)}
        data['manifest.json'] = (json.dumps(manifest, ensure_ascii=False, indent=2) + '\n').encode()
        data['SHA256SUMS.txt'] = ''.join(f'{digest(content)}  {name}\n' for name, content in sorted(data.items())
                                        if name != 'SHA256SUMS.txt').encode()

    output = output.resolve()
    if output.exists() or (output.is_relative_to(ROOT) and not (
            output.is_relative_to(ROOT / 'build') or output.is_relative_to(ROOT / 'dist'))):
        raise ValueError('Select a new export under build/, dist/ or outside the checkout')
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        stage = Path(tmp) / 'export'
        for name, content in data.items():
            file = stage / PurePosixPath(name)
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(content)
        export_files(stage, platform)
        stage.rename(output)
    return {'files': len(data), 'added_artwork': len(added)}


def package(directory, platform, destination):
    if platform not in PLATFORMS:
        raise ValueError('Unsupported platform')
    data, manifest, captured = export_files(directory, platform)
    destination = destination.resolve()
    source = directory.resolve(strict=True)
    if destination == source or destination.is_relative_to(source):
        raise ValueError('Package output must not be inside its export source')
    if destination.is_relative_to(ROOT) and not any(destination == base or destination.is_relative_to(base)
            for base in (ROOT / 'build', ROOT / 'dist')):
        raise ValueError('Package output must be under build/ or dist/, or outside the repository')
    destination.mkdir(parents=True, exist_ok=True)
    identity = digest(data['manifest.json'])[:16]
    kind = 'captures' if captured else 'backgrounds'
    name = f'xdzip-{platform}-marketing-{kind}-{identity}.zip'
    target = destination / name
    # Exclusive creation prevents accidental replacement; remove only our own incomplete output.
    with target.open('xb') as stream:
        try:
            with zipfile.ZipFile(stream, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=6) as archive:
                for name, content in sorted(data.items()):
                    info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
                    info.compress_type = zipfile.ZIP_DEFLATED
                    info.external_attr = 0o100644 << 16
                    archive.writestr(info, content)
            stream.flush()
        except BaseException:
            target.unlink(missing_ok=True)
            raise
    try:
        with zipfile.ZipFile(target) as archive:
            if sorted(archive.namelist()) != sorted(data) or archive.testzip() is not None:
                raise ValueError('Package inventory or CRC verification failed')
            for name, content in data.items():
                if digest(archive.read(name)) != digest(content):
                    raise ValueError(f'Package digest differs: {name}')
    except BaseException:
        target.unlink(missing_ok=True)
        raise
    package_sha = digest(target.read_bytes())
    print(json.dumps({'platform': platform, 'file': target.name, 'bytes': target.stat().st_size,
                      'sha256': package_sha, 'captured_languages': manifest.get('captured_languages', []),
                      'status': kind}, ensure_ascii=False))
    return target


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--platform', choices=PLATFORMS, required=True)
    parser.add_argument('--input', type=Path, required=True, help='completed marketing export directory')
    parser.add_argument('--output-dir', type=Path, default=ROOT / 'build/marketing-packages')
    args = parser.parse_args()
    package(args.input, args.platform, args.output_dir)


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, UnicodeError, json.JSONDecodeError, zipfile.BadZipFile) as error:
        raise SystemExit(str(error)) from error
