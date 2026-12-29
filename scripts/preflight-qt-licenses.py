"""Fill or verify the exact pinned runtime notice inputs before compilation."""
import argparse

from runtime_attribution import ROOT, license_materials

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--offline', action='store_true')
args = parser.parse_args()
cache = ROOT / 'build/review/qt-license-cache'
materials = license_materials(None, cache, offline=args.offline)
if {path.name for path in cache.iterdir()} != {key + '.txt' for key in materials}:
    raise ValueError('Unexpected Qt license cache content')
print(f'Validated {len(materials)} pinned Qt license texts')
