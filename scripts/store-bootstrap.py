"""Recover an initial R2 publishing export from verified public artwork and published copy."""
import argparse
import json
from pathlib import Path
import tempfile

import store_assets as assets
import store_listing as store
import store_partner as partner
from store_assets import digest, encode, require


def bootstrap(before, catalog, images, output):
    root = output.resolve()
    require(not root.exists() and (root.is_relative_to(assets.ROOT / 'build') or
            not root.is_relative_to(assets.ROOT)), 'Choose a new output directory under build/ or outside Git')
    data = {}
    for lang in store.SOURCES:
        base = before['listings'][lang.lower()]['baseListing']
        for key, filename in store.COPY.items():
            value = base[key]
            text = '\n'.join(value) if isinstance(value, list) else value
            data[f'{lang}/text/{filename}.txt'] = (text + '\n').encode()
        titles = {}
        for name, scene, entry in zip(store.FILES, store.SCENES, catalog[lang]):
            file = store.path(lang, name)
            content = (images / file).read_bytes()
            require(digest(content) == entry['sha256'], 'Original artwork differs from public Store ' + file)
            data[file] = content
            titles[scene] = entry['caption']
        data[f'{lang}/text/scenes.json'] = encode(dict(platform='windows', language=lang, screenshot_captions=titles))
    data['manifest.json'] = encode(dict(schema_version=1, platform='windows', status='published-artwork',
        source_submission=before['id'], captured_languages=sorted(store.SOURCES),
        provenance_note='Published promotional composites and listing copy only. No raw captures or branding archive.',
        assets=[dict(file=k, bytes=len(v), sha256=digest(v), language=k.split('/')[0]) for k, v in sorted(data.items())]))
    data['SHA256SUMS.txt'] = ''.join(f'{digest(v)}  {k}\n' for k, v in sorted(data.items())).encode()
    _, upload, _, changed = store.prepare(before, before['applicationPackages'][0]['version'], None, {}, data, catalog)
    require(not upload and not changed, 'Published per-region customizations cannot be represented by one source')
    root.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root.parent) as tmp:
        stage = Path(tmp) / 'export'
        for name, content in data.items():
            path = stage / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)
        assets.package.export_files(stage, 'windows')
        stage.rename(root)
    print(f"Verified {len(data)} files from published submission {before['id']}, zero listing changes")


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--images', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--product', required=True)
    args = parser.parse_args()
    try:
        client = partner.Partner(args.product)
        sid, _ = client.app()
        baseline = client.get(sid)
        public = partner.catalog(args.product)
        require(client.app()[0] == sid, 'Published submission changed, repeat the export')
        bootstrap(baseline, public, args.images, args.output)
    except Exception as error:
        raise SystemExit(str(error) if type(error) == ValueError else 'Bootstrap failed: ' + type(error).__name__) from None
