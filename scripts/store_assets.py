"""Content-addressed snapshots of checked Store exports, shared across platforms."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import importlib.util
import json
import os
from pathlib import Path, PurePosixPath
import re
import tempfile

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('marketing_package', ROOT / 'scripts/package-marketing-assets.py')
package = importlib.util.module_from_spec(spec)
spec.loader.exec_module(package)
digest = package.digest
HASH = re.compile('[0-9a-f]{64}')
MAX_FILE = 32 * 1024 * 1024


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False).encode()


class StoreError(ValueError):
    """A diagnostic safe for the Actions log."""


def require(condition, message):
    if not condition:
        raise StoreError(message)


class R2:
    """Only issue requests against the account's fixed default-jurisdiction endpoint."""
    def __init__(self):
        import boto3
        from botocore.config import Config
        account = os.environ.get('R2_ACCOUNT_ID', '')
        self.bucket = os.environ.get('R2_BUCKET', 'xdzip-assets')
        require(re.fullmatch('[a-f0-9]{32}', account) and re.fullmatch('[a-z0-9][a-z0-9-]{1,61}[a-z0-9]', self.bucket),
                'Check R2_ACCOUNT_ID and R2_BUCKET')
        require(all(os.environ.get(n) for n in ('R2_ACCESS_KEY_ID', 'R2_SECRET_ACCESS_KEY')), 'Missing R2 credentials')
        self.client = boto3.client(
            's3', region_name='auto', endpoint_url=f'https://{account}.r2.cloudflarestorage.com',
            aws_access_key_id=os.environ['R2_ACCESS_KEY_ID'], aws_secret_access_key=os.environ['R2_SECRET_ACCESS_KEY'],
            config=Config(signature_version='s3v4', s3={'addressing_style': 'path'},
                          request_checksum_calculation='when_required', retries={'total_max_attempts': 3},
                          connect_timeout=10, read_timeout=60))

    def get(self, key):
        from botocore.exceptions import ClientError
        try:
            response = self.client.get_object(Bucket=self.bucket, Key=key)
            with response['Body'] as stream:
                data = stream.read(MAX_FILE + 1)
            require(len(data) <= MAX_FILE and len(data) == response['ContentLength'], 'Unexpected R2 object size')
            return data, response['ETag']
        except ClientError as exc:
            if exc.response['Error']['Code'] == 'NoSuchKey':
                return None, None
            raise ValueError('R2 read failed, check bucket and credentials') from None

    def put(self, key, data, etag=None):
        from botocore.exceptions import ClientError
        condition = {'IfMatch': etag} if etag else {'IfNoneMatch': '*'}
        try:
            self.client.put_object(Bucket=self.bucket, Key=key, Body=data, **condition)
        except ClientError as exc:
            if exc.response['ResponseMetadata']['HTTPStatusCode'] not in (409, 412):
                raise ValueError('R2 write failed, check bucket and credentials') from None
        require(self.get(key)[0] == data, 'R2 conflict or incomplete write, run diff again')


def validate(index, platform):
    require(platform in package.PLATFORMS and index.get('platform') == platform and index.get('schema') == 1,
            'Snapshot platform or schema mismatch')
    files = index['files']
    require({'manifest.json', 'SHA256SUMS.txt'} <= files.keys() and len(files) <= 5000, 'Incomplete snapshot')
    seen = set()
    for name, entry in files.items():
        parts = name.split('/')
        require(all(re.fullmatch(r'[\w.-]+', part) and not part.endswith('.') and
                    not re.fullmatch(r'(?i)(con|prn|aux|nul|com[0-9]|lpt[0-9])(\..*)?', part)
                    for part in parts) and name.casefold() not in seen, 'Unsafe or duplicate snapshot path')
        seen.add(name.casefold())
        require(HASH.fullmatch(entry['sha256']) and type(entry['bytes']) is int and 0 <= entry['bytes'] <= MAX_FILE,
                'Invalid snapshot object')
    require(sum(v['bytes'] for v in files.values()) <= 1024**3, 'Snapshot exceeds size limit')


def snapshot(data, platform):
    index = {'schema': 1, 'platform': platform,
             'files': {k: {'sha256': digest(v), 'bytes': len(v)} for k, v in data.items()}}
    validate(index, platform)
    return index


def latest(store, platform):
    content, etag = store.get(f'{platform}/latest.json')
    if content is None:
        return None, None
    revision = json.loads(content)['snapshot']
    require(HASH.fullmatch(revision), 'Invalid R2 head')
    return revision, etag


def resolve(store, platform, revision=None):
    if not revision or revision == 'latest':
        revision, _ = latest(store, platform)
    require(revision and HASH.fullmatch(revision), 'Missing or invalid R2 snapshot')
    content, _ = store.get(f'{platform}/manifests/{revision}.json')
    require(content is not None and digest(content) == revision, 'R2 manifest hash mismatch')
    index = json.loads(content)
    validate(index, platform)
    return revision, index


def object_key(platform, sha):
    return f'{platform}/objects/{sha[:2]}/{sha}'


def fetch(store, index, names):
    def read(sha):
        content, _ = store.get(object_key(index['platform'], sha))
        require(content is not None and digest(content) == sha, 'Missing or corrupt R2 object')
        return sha, content
    entries = {name: index['files'][name] for name in names}
    with ThreadPoolExecutor(max_workers=8) as pool:
        blobs = dict(pool.map(read, sorted({e['sha256'] for e in entries.values()})))
    require(all(len(blobs[e['sha256']]) == e['bytes'] for e in entries.values()), 'R2 size mismatch')
    return {name: blobs[e['sha256']] for name, e in entries.items()}


def sync(store, platform, directory, *, push=False, allow_removals=False, initialize=None):
    data, manifest, _ = package.export_files(directory, platform)
    index = snapshot(data, platform)
    raw = encode(index)
    revision = digest(raw)
    if initialize is not None:
        require(initialize == revision, 'Initial snapshot differs from the approved digest')
    previous, etag = latest(store, platform)
    if initialize is not None:
        require(previous in (None, revision), 'Refusing to replace an existing snapshot')
    old = resolve(store, platform, previous)[1]['files'] if previous else {}
    changed = sorted(k for k, v in index['files'].items() if old.get(k) != v)
    removed = sorted(old.keys() - data.keys())
    result = dict(snapshot=revision, previous=previous, changed=changed, removed=removed, files=len(data))
    if not push or revision == previous:
        return result
    require(not removed or allow_removals, 'Files would disappear from latest. Inspect diff before --allow-removals')
    require(manifest.get('status') != 'backgrounds-only', 'Backgrounds alone cannot be released')
    objects = {index['files'][name]['sha256']: data[name] for name in changed}

    def ensure(sha):
        key = object_key(platform, sha)
        current, _ = store.get(key)
        if current is None:
            store.put(key, objects[sha])
            return 1
        require(current == objects[sha], 'Existing R2 object is corrupt')
        return 0

    with ThreadPoolExecutor(max_workers=8) as pool:
        result['uploaded'] = sum(pool.map(ensure, objects))
    store.put(f'{platform}/manifests/{revision}.json', raw)
    store.put(f'{platform}/latest.json', encode({'snapshot': revision}), etag)
    return result


def pull(store, platform, output, revision=None):
    revision, index = resolve(store, platform, revision)
    output = output.resolve()
    require(not output.exists() and (not output.is_relative_to(ROOT) or
            output.is_relative_to(ROOT / 'build') or output.is_relative_to(ROOT / 'dist')),
            'Select a new export under build/, dist/ or outside the checkout')
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        stage = Path(tmp) / 'export'
        for name, content in fetch(store, index, index['files']).items():
            file = stage / PurePosixPath(name)
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(content)
        package.export_files(stage, platform)
        stage.rename(output)
    return dict(snapshot=revision, files=len(index['files']))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', choices=('push', 'diff', 'pull'))
    parser.add_argument('--platform', choices=package.PLATFORMS, required=True)
    parser.add_argument('--input', type=Path)
    parser.add_argument('--output', type=Path)
    parser.add_argument('--snapshot')
    parser.add_argument('--allow-removals', action='store_true')
    args = parser.parse_args()
    if args.command == 'pull':
        if not args.output or args.input or args.allow_removals:
            parser.error('pull requires --output and optionally --snapshot')
        result = pull(R2(), args.platform, args.output, args.snapshot)
    else:
        if not args.input or args.output or args.snapshot or (args.allow_removals and args.command != 'push'):
            parser.error('push/diff require --input, only push accepts --allow-removals')
        result = sync(R2(), args.platform, args.input, push=args.command == 'push', allow_removals=args.allow_removals)
    print(json.dumps(result, indent=2))
