#!/usr/bin/env python3
"""Collect source-pinned license notices for xdzip distributions (stdlib only)."""
import json
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import runpy
import argparse
from sbom import source_bom
from runtime_rust import runtime_candidates
from native_runtime_materials import prepare
from rar_mapping_materials import collect as collect_rar_mapping_materials
from brotli_data_materials import collect as collect_brotli_data_materials
from ui_fonts import load_manifest, native_fonts

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('output', type=Path)
parser.add_argument('--sparkle-sdk', type=Path)
parser.add_argument('--qt-prefix', type=Path)
parser.add_argument('--font-dir', type=Path, default=root/'build/desktop/generated/fonts')
arguments = parser.parse_args()
font_manifest = load_manifest(arguments.font_dir)
out = arguments.output
out.mkdir(parents=True, exist_ok=True)
native_materials = prepare(out, {'win32': 'windows', 'darwin': 'macos'}.get(sys.platform, 'linux'))
notice_files = []
notice_files.extend(out/item['file'] for item in native_materials['files'])
rar_mapping_files, rar_mapping_record = collect_rar_mapping_materials(out)
notice_files += rar_mapping_files
brotli_data_files, brotli_data_record = collect_brotli_data_materials(out)
notice_files += brotli_data_files
native_dependencies = []
if arguments.qt_prefix:
    from qt_network_materials import collect as collect_network
    network_files, network_dependency = collect_network(arguments.qt_prefix.resolve(), out)
    notice_files += network_files
    native_dependencies.append(network_dependency)
from native_codec_materials import notices as codec_notices
codec_files, codec_dependencies = codec_notices(out)
notice_files += codec_files
native_dependencies += codec_dependencies
if sys.platform == 'darwin':
    from sparkle_bundle import configuration, write_notice
    sparkle_sdk = arguments.sparkle_sdk or root/'build/toolchain/Sparkle'/configuration()['framework_build']['variant']
    notice_files += write_notice(sparkle_sdk.resolve(), out)
    native_dependencies.append(configuration())
shutil.copyfile(root / 'LICENSE', out / 'xdzip-Apache-2.0.txt')
notice_files.append(out / 'xdzip-Apache-2.0.txt')
shutil.copyfile(root / 'COPYRIGHT', out / 'xdzip-COPYRIGHT.txt')
notice_files.append(out / 'xdzip-COPYRIGHT.txt')
host = next(line.removeprefix('host: ') for line in subprocess.check_output(['rustc', '-vV'], text=True).splitlines() if line.startswith('host: '))
metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--locked', '--format-version', '1', '--filter-platform', host], cwd=root, text=True))
resolved = {node['id'] for node in metadata['resolve']['nodes']}
inventory = []
for package in metadata['packages']:
    if package['source'] is None or package['id'] not in resolved:
        continue
    source = Path(package['manifest_path']).parent
    target = out / f'{package["name"]}-{package["version"]}'
    target.mkdir(exist_ok=True)
    notices = [p for p in source.iterdir() if p.is_file() and p.name.upper().startswith(('LICENSE', 'LICENCE', 'COPYING', 'COPYRIGHT', 'NOTICE'))]
    # This published crate places the full MIT grant and copyright in AUTHORS.
    # Pin that exception; an arbitrary author list is not a license notice.
    if not notices and (package['name'], package['version']) == ('r-efi', '6.0.0'):
        notice = source / 'AUTHORS'
        if notice.is_file() and hashlib.sha256(notice.read_bytes()).hexdigest() == 'd027e91dbc9cdbb2f1190068e498bd6b61cff022b6a032b191021ba658d96111':
            notices = [notice]
    if not notices and (package['name'], package['version']) == ('alloc-stdlib', '0.2.4'):
        pins = json.loads((root/'scripts/rust-vendor-notice-sources.json').read_text(encoding='utf-8'))
        pin = next(item for item in pins['packages'] if item['vendor_directory'] == 'alloc-stdlib-0.2.4')
        notice = root / pin['notices'][0]['repo_file']
        if (hashlib.sha256((source/'Cargo.toml').read_bytes()).hexdigest() == pin['manifest_sha256']
                and hashlib.sha256(notice.read_bytes()).hexdigest() == pin['notices'][0]['sha256']):
            notices = [notice]
    if not notices:
        raise SystemExit(f'Missing upstream notices: {package["name"]}')
    # The embedded PDF substitute fonts and character maps have their own
    # distribution notices in addition to the Rust crates' licenses.
    for relative in {'hayro-font': ['assets/LICENSE_FOXIT', 'assets/README.md'],
                     'hayro-cmap': ['assets/LICENSE.txt', 'assets/README.md']}.get(package['name'], []):
        destination = target / relative
        destination.parent.mkdir(exist_ok=True)
        shutil.copyfile(source / relative, destination)
        notice_files.append(destination)
    for notice in notices:
        shutil.copyfile(notice, target / notice.name)
        notice_files.append(target / notice.name)
    inventory.append({k: package[k] for k in ('name', 'version', 'license', 'repository')})
shutil.copytree(root / 'third_party/qt', out / 'Qt-6.8.2', dirs_exist_ok=True)
notice_files += [out/'Qt-6.8.2'/p.relative_to(root/'third_party/qt') for p in (root/'third_party/qt').rglob('*') if p.is_file()]
shutil.copyfile(root / 'design/assets/fonts/OFL.txt', out / 'Xdzip-Design-Sans-SC-OFL.txt')
notice_files.append(out / 'Xdzip-Design-Sans-SC-OFL.txt')
for item in native_fonts(font_manifest)[1:]:
    notice = out / (Path(item['path']).stem + '-OFL.txt')
    shutil.copyfile(root / item['license']['path'], notice)
    notice_files.append(notice)
(out / 'rust-dependencies.json').write_text(json.dumps(inventory, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
(out / 'target.json').write_text(json.dumps({'rust_host': host, 'scope': 'Host-resolved workspace dependencies, including build tools; Cargo.lock retains all targets'}, indent=2) + '\n', encoding='utf-8')

version = runpy.run_path(str(root/'scripts/sync-version.py'))['version_info']()
display_version = version.pop('display_version')
# Map Cargo's path-bearing opaque IDs to stable references before writing evidence.
references = {p['id']: 'cargo:'+p['name']+'@'+p['version']+':'+hashlib.sha256((p['source'] or 'workspace').encode()).hexdigest()[:12]
              for p in metadata['packages'] if p['id'] in resolved}
assets = []
for relative, license_id in [('design/assets/brand/xdzip.svg','Apache-2.0'),
                             ('design/assets/file-associations/xdzip-zip-master.svg','Apache-2.0'),
                             ('third_party/brotli-rfc7932/dictionary.bin','BSD-3-Clause')]:
    assets.append({'path':relative, 'license':license_id, 'sha256':hashlib.sha256((root/relative).read_bytes()).hexdigest()})
for item in [font_manifest['subset'], *native_fonts(font_manifest)]:
    assets.append({'path':'generated/fonts/'+item['path'], 'license':'OFL-1.1', 'sha256':item['sha256']})
revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip()
source_inventory = {
    'schema_version': 1, 'product': 'xdzip', 'version_source': version,
    'display_version': display_version, 'revision': revision, 'dirty': bool(subprocess.check_output(['git', 'status', '--porcelain', '--untracked-files=normal'], cwd=root, text=True)), 'rust_host': host,
    'rust_packages': [dict({k: p[k] for k in ('name', 'version', 'license', 'repository')}, bom_ref=references[p['id']], source_kind='registry' if (p['source'] or '').startswith('registry+') else 'git' if p['source'] else 'workspace')
                      for p in metadata['packages'] if p['id'] in resolved],
    'rust_dependencies': [{'ref':references[n['id']], 'dependsOn':sorted({references[d['pkg']] for d in n['deps'] if d['pkg'] in references})}
                          for n in metadata['resolve']['nodes'] if n['id'] in references],
    'rust_runtime_candidates': runtime_candidates(metadata, references, host),
    'assets': assets,
    'qt_declared_product_modules': ['Core', 'Gui', 'Network', 'Qml', 'Quick', 'QuickControls2', 'Widgets'],
    'qt_version': '6.8.2',
    'native_dependencies': native_dependencies,
    'limited_reference_materials': [rar_mapping_record],
    'normative_format_data': [brotli_data_record],
    'font': font_manifest,
    'notice_hashes': [{'file': p.relative_to(out).as_posix(), 'sha256': hashlib.sha256(p.read_bytes()).hexdigest()}
                      for p in sorted(notice_files)],
    'limits': ['Source-resolved host build inventory, including build tools, not an installed artifact SBOM.',
               'Declared Qt product modules do not inventory all transitive deployed libraries or plugins.',
               'Signed packages, deployed dependency completeness and licensing obligations still require release review.']
}
(out / 'build-inventory.json').write_text(json.dumps(source_inventory, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
(out / 'source-build.cdx.json').write_text(json.dumps(source_bom(source_inventory), indent=2) + '\n', encoding='utf-8')
print(f'Collected {len(inventory)} external Rust notice sets and a versioned source build inventory')
