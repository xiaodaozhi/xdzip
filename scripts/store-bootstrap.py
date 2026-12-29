"""Recover an initial R2 publishing export from verified public artwork and published copy."""
import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import tempfile
from urllib.request import build_opener

import store_assets as assets
import store_listing as store
import store_partner as partner
from store_assets import digest, encode, require


def published_copy(before):
    return {lang: {k: before['listings'][lang.lower()]['baseListing'][k] for k in store.COPY}
            for lang in store.SOURCES}


def export_data(sid, copy, catalog, images):
    files = store.catalog_files(catalog)
    data = {}
    for lang in store.SOURCES:
        base = copy[lang]
        for key, filename in store.COPY.items():
            value = base[key]
            text = '\n'.join(value) if isinstance(value, list) else value
            data[f'{lang}/text/{filename}.txt'] = (text + '\n').encode()
        titles = {}
        for name, scene, entry in zip(files, store.PUBLICATION_SCENES, catalog[lang]):
            file = store.path(lang, name)
            content = images[file]
            require(digest(content) == entry['sha256'], 'Original artwork differs from public Store ' + file)
            data[file] = content
            titles[scene] = entry['caption']
        data[f'{lang}/text/scenes.json'] = encode(dict(platform='windows', language=lang, screenshot_captions=titles))
    data['manifest.json'] = encode(dict(schema_version=1, platform='windows', status='published-artwork',
        source_submission=sid, captured_languages=sorted(store.SOURCES),
        provenance_note='Published promotional composites and listing copy only. No raw captures or branding archive.',
        assets=[dict(file=k, bytes=len(v), sha256=digest(v), language=k.split('/')[0]) for k, v in sorted(data.items())]))
    data['SHA256SUMS.txt'] = ''.join(f'{digest(v)}  {k}\n' for k, v in sorted(data.items())).encode()
    return data


def save_export(data, output):
    root = output.resolve()
    require(not root.exists() and (root.is_relative_to(assets.ROOT / 'build') or
            not root.is_relative_to(assets.ROOT)), 'Choose a new output directory under build/ or outside Git')
    root.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root.parent) as tmp:
        stage = Path(tmp) / 'export'
        for name, content in data.items():
            path = stage / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)
        assets.package.export_files(stage, 'windows')
        stage.rename(root)


def bootstrap(before, catalog, images, output):
    files = store.catalog_files(catalog)
    paths = (store.path(lang, name) for lang in store.SOURCES for name in files)
    files = {path: (images / path).read_bytes() for path in paths}
    data = export_data(before['id'], published_copy(before), catalog, files)
    _, upload, _, changed = store.prepare(before, before['applicationPackages'][0]['version'], None, {}, data, catalog)
    require(not upload and not changed, 'Published per-region customizations cannot be represented by one source')
    save_export(data, output)
    print(f"Verified {len(data)} files from published submission {before['id']}, zero listing changes")


def destination():
    account = os.environ.get('R2_ACCOUNT_ID', '')
    bucket = os.environ.get('R2_BUCKET', '')
    require(re.fullmatch('[0-9a-f]{32}', account) and bucket, 'Missing R2 destination')
    return digest(encode([account, bucket]))


def handoff(client):
    sid, pending = client.app()
    require(not pending, 'Resolve the active Store submission before initializing')
    before = client.get(sid)
    catalog = partner.catalog(client.product, include_uri=True)
    store.prepare(before, before['applicationPackages'][0]['version'], None, {}, {}, catalog)
    copy = published_copy(before)
    for code, lang in store.MAPPING.items():
        base = before['listings'][code]['baseListing']
        require(all(base[k] == v for k, v in copy[lang].items()), 'Regional copy differs ' + code)
    require(client.app() == (sid, ''), 'Store changed during initialization')
    # Only published values cross jobs. Never transfer raw submission records, IDs for uploads or SAS URLs.
    message = encode(dict(sid=sid, copy=copy, catalog=catalog, destination=destination()))
    require(len(message) <= 90000, 'Published copy exceeds the job handoff limit')
    print(f'Checked {len(store.MAPPING)} listings for submission {sid}')
    return base64.b64encode(message).decode()


def download(entry):
    uri = entry['uri']
    require(re.fullmatch(r'//store-images\.s-microsoft\.com/image/[a-zA-Z0-9._/-]+', uri)
            and '..' not in uri, 'Unexpected public artwork address')
    # Without format=png the CDN can return a re-encoded image.
    with build_opener(store.listing['NoRedirect']()).open('https:' + uri + '?format=png', timeout=60) as response:
        png = response.read(5_000_001)
    require(len(png) <= 5_000_000 and digest(png) == entry['sha256'], 'Public PNG does not match Store hash')
    return png


def initialize(bucket, message, approved):
    require(assets.HASH.fullmatch(approved), 'Provide the approved snapshot SHA-256')
    record = json.loads(base64.b64decode(message, validate=True))
    require(record['destination'] == destination(), 'Writer account or bucket differs from Store reader')
    catalog = record['catalog']
    files = store.catalog_files(catalog)
    entries = {store.path(lang, name): item for lang in store.SOURCES
               for name, item in zip(files, catalog[lang])}
    with ThreadPoolExecutor(max_workers=5) as pool:
        images = dict(zip(entries, pool.map(download, entries.values())))
    data = export_data(record['sid'], record['copy'], catalog, images)
    decoded = store.materials(data)
    require(all(decoded[lang][0] == record['copy'][lang] for lang in store.SOURCES),
            'Restored text differs from published copy')
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / 'approved'
        save_export(data, root)
        if bucket is None:
            require(digest(encode(assets.snapshot(data, 'windows'))) == approved,
                    'Initial snapshot differs from the approved digest')
            print(f'Preview verified {len(data)} files, snapshot {approved}. No R2 access.')
            return
        result = assets.sync(bucket, 'windows', root, push=True, initialize=approved)
    revision, index = assets.resolve(bucket, 'windows')
    require(revision == approved and assets.fetch(bucket, index, index['files']) == data,
            'R2 readback differs from approved export')
    print(f"Verified {len(data)} files, {result.get('uploaded', 0)} new objects, snapshot {revision}")
    if cleanup := result.get('cleanup'):
        print(f"Removed {cleanup['deleted_objects']} expired unreferenced objects ({cleanup['deleted_bytes']} bytes)")


def remote(action):
    if action == 'initialize':
        initialize(assets.R2(), os.environ['PUBLISHED'], os.environ['APPROVED_SNAPSHOT'])
        return
    message = handoff(partner.Partner(os.environ['XDZIP_STORE_PRODUCT_ID']))
    if action == 'preview':
        initialize(None, message, os.environ['APPROVED_SNAPSHOT'])
    else:
        with open(os.environ['GITHUB_OUTPUT'], 'a', encoding='utf-8') as stream:
            print('published=' + message, file=stream)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--images', type=Path)
    parser.add_argument('--output', type=Path)
    parser.add_argument('--product')
    parser.add_argument('--remote', choices=('read', 'preview', 'initialize'))
    args = parser.parse_args()
    if not args.remote and not (args.product and args.output and args.images):
        parser.error('Local export requires --product, --images and --output')
    try:
        if args.remote:
            remote(args.remote)
            raise SystemExit(0)
        client = partner.Partner(args.product)
        sid, _ = client.app()
        baseline = client.get(sid)
        public = partner.catalog(args.product)
        require(client.app()[0] == sid, 'Published submission changed, repeat the export')
        bootstrap(baseline, public, args.images, args.output)
    except Exception as error:
        raise SystemExit(str(error) if isinstance(error, (assets.StoreError, partner.RequestFailed))
                         else 'Bootstrap failed: ' + type(error).__name__) from None
