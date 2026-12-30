"""Content-addressed snapshots of checked Store exports, shared across platforms."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager, nullcontext
from datetime import datetime, timedelta, timezone
import importlib.util
import json
import os
from pathlib import Path, PurePosixPath
import re
import tempfile
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('marketing_package', ROOT / 'scripts/package-marketing-assets.py')
package = importlib.util.module_from_spec(spec)
spec.loader.exec_module(package)
digest = package.digest
HASH = re.compile('[0-9a-f]{64}')
MAX_FILE = 32 * 1024 * 1024
DEFAULT_RETENTION_AGE_DAYS = 30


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
        self.scope = digest(f'{account}/{self.bucket}'.encode())
        self.client = boto3.client(
            's3', region_name='auto', endpoint_url=f'https://{account}.r2.cloudflarestorage.com',
            aws_access_key_id=os.environ['R2_ACCESS_KEY_ID'], aws_secret_access_key=os.environ['R2_SECRET_ACCESS_KEY'],
            config=Config(signature_version='s3v4', s3={'addressing_style': 'path'},
                          request_checksum_calculation='when_required', retries={'total_max_attempts': 3},
                          connect_timeout=10, read_timeout=60))

    def get(self, key):
        from botocore.exceptions import BotoCoreError, ClientError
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
        except BotoCoreError:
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

    def inventory(self, prefix):
        from botocore.exceptions import BotoCoreError, ClientError
        entries = {}
        try:
            pages = self.client.get_paginator('list_objects_v2').paginate(Bucket=self.bucket, Prefix=prefix)
            for page in pages:
                for item in page.get('Contents', []):
                    key = item['Key']
                    require(key.startswith(prefix) and key not in entries, 'Unexpected or duplicate R2 inventory key')
                    entries[key] = {'etag': item['ETag'], 'bytes': item['Size'],
                                    'modified': item['LastModified'].astimezone(timezone.utc).isoformat()}
        except (BotoCoreError, ClientError):
            raise StoreError('R2 inventory failed, check bucket and credentials') from None
        return entries

    def delete_verified(self, key):
        from botocore.exceptions import BotoCoreError, ClientError
        try:
            self.client.delete_object(Bucket=self.bucket, Key=key)
        except (BotoCoreError, ClientError):
            raise StoreError(f'R2 deletion failed for {key}. Generate a fresh plan before retrying') from None
        require(self.get(key)[0] is None, f'R2 deletion could not be verified for {key}')


def lock_key(platform):
    require(platform in package.PLATFORMS, 'Invalid platform for the R2 write lock')
    return f'{platform}/write-lock.json'


def lock_state(store, platform):
    raw, etag = store.get(lock_key(platform))
    if raw is None:
        return {}, etag
    record = json.loads(raw)
    require(isinstance(record, dict) and record.get('state') in ('idle', 'held') and etag,
            f'Invalid {platform} R2 write lock')
    if record['state'] == 'held':
        token = record.get('token')
        require(isinstance(token, str) and re.fullmatch('[a-f0-9]{32}', token), f'Invalid {platform} R2 write lock token')
    return record, etag


def release_write_lock(store, platform, token):
    record, etag = lock_state(store, platform)
    require(record.get('state') == 'held' and record.get('token') == token,
            f'The {platform} R2 write lock has a different owner')
    store.put(lock_key(platform), encode({'state': 'idle', 'released': token}), etag)


@contextmanager
def write_lock(store, platform):
    record, etag = lock_state(store, platform)
    require(record.get('state') != 'held',
            f"{platform} R2 writes are locked by {record.get('token')}. Check the active operation before retrying")
    token = uuid4().hex
    held = {'state': 'held', 'token': token, 'started_at': datetime.now(timezone.utc).isoformat()}
    store.put(lock_key(platform), encode(held), etag)
    try:
        yield token
    finally:
        release_write_lock(store, platform, token)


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


def retention_time(value):
    instant = datetime.fromisoformat(value)
    require(instant.utcoffset() is not None, 'R2 timestamps and plan cutoffs must include a timezone')
    return instant.astimezone(timezone.utc)


def retention_plan(store, platform, cutoff, retire=(), *, token=None):
    require(platform in package.PLATFORMS, 'Invalid platform in the cleanup plan')
    require(len(retire) == len(set(retire)) and all(HASH.fullmatch(sha) for sha in retire),
            'Retirement requires distinct, complete snapshot digests')
    lock = lock_state(store, platform)
    holder = lock[0].get('token')
    require(holder == token, f'{platform} R2 writes are locked by {holder}. Check the active operation before retrying')
    head = latest(store, platform)
    manifest_prefix = f'{platform}/manifests/'
    object_prefix = f'{platform}/objects/'
    manifest_list = store.inventory(manifest_prefix)
    object_list = store.inventory(object_prefix)

    snapshots = {}
    references = set()
    for key, metadata in sorted(manifest_list.items()):
        match = re.fullmatch(re.escape(manifest_prefix) + r'([a-f0-9]{64})\.json', key)
        require(match is not None, f'Unrecognized manifest key under {manifest_prefix}. Cleanup stopped')
        revision = match[1]
        _, index = resolve(store, platform, revision)
        snapshots[revision] = {'key': key, **metadata}
        for entry in index['files'].values():
            blob = object_key(platform, entry['sha256'])
            require(object_list.get(blob, {}).get('bytes') == entry['bytes'],
                    f'Snapshot {revision} refers to a missing or incomplete object. Cleanup stopped')
            references.add(blob)

    require(head[0] is None or head[0] in snapshots, 'The latest pointer has no readable manifest')
    newest = max((retention_time(item['modified']) for item in snapshots.values()), default=None)
    protected = {revision for revision, item in snapshots.items() if retention_time(item['modified']) == newest}
    if head[0]:
        protected.add(head[0])
    retired = []
    for revision in sorted(retire):
        require(revision in snapshots, f'Snapshot {revision} is not in this platform inventory')
        require(revision not in protected, f'Snapshot {revision} is current or the newest and cannot be retired')
        item = snapshots[revision]
        require(retention_time(item['modified']) <= cutoff, f'Snapshot {revision} has not reached the minimum age')
        retired.append({'snapshot': revision, **item})

    objects = []
    ignored = 0
    for key, item in sorted(object_list.items()):
        match = re.fullmatch(re.escape(object_prefix) + r'([a-f0-9]{2})/([a-f0-9]{64})', key)
        if not match or object_key(platform, match[2]) != key:
            ignored += 1
            continue
        if key not in references and retention_time(item['modified']) <= cutoff:
            objects.append({'key': key, **item})

    require(latest(store, platform) == head and lock_state(store, platform) == lock,
            f'{platform} R2 state changed during inventory. Generate a fresh plan')
    return {'schema': 1, 'bucket': store.bucket, 'scope': store.scope, 'platform': platform,
            'cutoff': cutoff.isoformat(), 'latest': head[0], 'protected_snapshots': sorted(protected),
            'inventory_sha256': digest(encode([head, manifest_list, object_list])),
            'snapshot_count': len(snapshots), 'referenced_objects': len(references), 'ignored_objects': ignored,
            'retire': retired, 'objects': objects, 'bytes': sum(item['bytes'] for item in retired + objects)}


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


def sync(store, platform, directory, *, push=False, allow_removals=False, initialize=None, independent=False,
         complete=False, expected_latest=None):
    data, manifest, _ = package.export_files(directory, platform)
    if complete:
        package.require_complete(data, platform)
    index = snapshot(data, platform)
    raw = encode(index)
    revision = digest(raw)
    if initialize is not None:
        require(initialize == revision, 'Initial snapshot differs from the approved digest')
    with write_lock(store, platform) if push else nullcontext() as token:
        return sync_index(store, platform, data, manifest, index, raw, revision, push=push,
                          allow_removals=allow_removals, initialize=initialize, independent=independent,
                          token=token, expected_latest=expected_latest)


def sync_index(store, platform, data, manifest, index, raw, revision, *, push, allow_removals, initialize, independent,
               token, expected_latest):
    previous, etag = latest(store, platform)
    if expected_latest is not None:
        require(previous in (expected_latest, revision), 'R2 latest differs from the reviewed base; compare again')
    if initialize is not None:
        require(previous in (None, revision), 'Refusing to replace an existing snapshot')
    old = resolve(store, platform, previous)[1]['files'] if previous and not independent else {}
    changed = sorted(k for k, v in index['files'].items() if old.get(k) != v)
    removed = sorted(old.keys() - data.keys())
    result = dict(snapshot=revision, previous=previous, changed=changed, removed=removed, files=len(data))
    if not push or (revision == previous and not independent):
        return result
    require(not removed or allow_removals, 'Files would disappear from latest. Inspect diff before --allow-removals')
    require(independent or manifest.get('status') != 'backgrounds-only', 'Backgrounds alone cannot be released')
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
    manifest_key = f'{platform}/manifests/{revision}.json'
    if independent and not result['uploaded'] and store.get(manifest_key)[0] == raw:
        return result
    store.put(manifest_key, raw)
    _, readback = resolve(store, platform, revision)
    require(readback == index and fetch(store, readback, readback['files']) == data,
            'Snapshot readback differs from the local export. Latest was not updated')
    result['verified_files'] = len(readback['files'])
    if not independent:
        store.put(f'{platform}/latest.json', encode({'snapshot': revision}), etag)
    cutoff = datetime.now(timezone.utc) - timedelta(days=DEFAULT_RETENTION_AGE_DAYS)
    try:
        plan = retention_plan(store, platform, cutoff, token=token)
        for item in plan['objects']:
            store.delete_verified(item['key'])
    except (ValueError, OSError, KeyError, TypeError) as exc:
        raise StoreError(f'Snapshot {revision} was committed; expired-object cleanup did not finish: {exc}') from None
    result['cleanup'] = {'deleted_objects': len(plan['objects']), 'deleted_bytes': plan['bytes']}
    return result


def latest_materials(store, platform):
    head, _ = latest(store, platform)
    if head or platform == 'windows':
        revision, index = resolve(store, platform, head)
        package.require_complete(index['files'], platform)
        return revision, index

    prefix = f'{platform}/manifests/'
    entries = store.inventory(prefix)
    keys = [key for key in entries if re.fullmatch(re.escape(prefix) + r'[a-f0-9]{64}\.json', key)]
    required = package.required_materials(platform)
    for key in sorted(keys, key=lambda name: (retention_time(entries[name]['modified']), name), reverse=True):
        revision, index = resolve(store, platform, key[len(prefix):-5])
        if required <= index['files'].keys():
            return revision, index
    raise StoreError(f'No complete {platform} marketing snapshot found')


def restore_target(output):
    output = output.resolve()
    require(not output.exists() and (not output.is_relative_to(ROOT) or
            output.is_relative_to(ROOT / 'build') or output.is_relative_to(ROOT / 'dist')),
            'Select a new export under build/, dist/ or outside the checkout')
    output.parent.mkdir(parents=True, exist_ok=True)
    return output


def restore(store, platform, output, revision, index):
    for name, content in fetch(store, index, index['files']).items():
        file = output / PurePosixPath(name)
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(content)
    data, _, _ = package.export_files(output, platform)
    require(snapshot(data, platform) == index, 'Downloaded files do not match the R2 snapshot')
    return dict(snapshot=revision, files=len(data))


def pull(store, platform, output, revision=None, *, complete=False):
    resolved = latest_materials(store, platform) if complete else resolve(store, platform, revision)
    output = restore_target(output)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        stage = Path(tmp) / 'export'
        result = restore(store, platform, stage, *resolved)
        stage.rename(output)
    return result


def pull_all(store, output):
    sources = {platform: latest_materials(store, platform) for platform in package.PLATFORMS}
    output = restore_target(output)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        stage = Path(tmp) / 'export'
        def download(platform):
            return restore(store, platform, stage / platform, *sources[platform])
        with ThreadPoolExecutor(max_workers=len(sources)) as pool:
            results = dict(zip(sources, pool.map(download, sources)))
        receipt = {'bucket': store.bucket, 'verified': results}
        (stage / 'verification.json').write_text(json.dumps(receipt, indent=2) + '\n', encoding='utf-8')
        stage.rename(output)
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', choices=('prepare', 'push', 'archive', 'diff', 'pull', 'pull-all'))
    parser.add_argument('--platform', choices=package.PLATFORMS)
    parser.add_argument('--input', type=Path)
    parser.add_argument('--artwork', type=Path)
    parser.add_argument('--output', type=Path)
    parser.add_argument('--snapshot')
    parser.add_argument('--expected-latest')
    parser.add_argument('--allow-removals', action='store_true')
    args = parser.parse_args()
    if args.command == 'pull-all':
        if not args.output or any((args.platform, args.input, args.artwork, args.snapshot,
                                   args.allow_removals, args.expected_latest)):
            parser.error('pull-all takes only --output')
        result = pull_all(R2(), args.output)
    elif not args.platform:
        parser.error('This command requires --platform')
    elif args.command == 'prepare':
        if not all((args.input, args.artwork, args.output)) or any((args.snapshot, args.allow_removals, args.expected_latest)):
            parser.error('prepare requires --input, --artwork and --output')
        result = package.prepare(args.input, args.artwork, args.platform, args.output)
    elif args.command == 'pull':
        if not args.output or any((args.input, args.artwork, args.allow_removals, args.expected_latest)):
            parser.error('pull requires --output and optionally --snapshot')
        result = pull(R2(), args.platform, args.output, args.snapshot, complete=args.snapshot in (None, 'latest'))
    else:
        if (not args.input or any((args.output, args.artwork, args.snapshot)) or
                ((args.allow_removals or args.expected_latest) and args.command != 'push')):
            parser.error('push/archive/diff require --input; only push accepts --allow-removals or --expected-latest')
        if args.expected_latest and not HASH.fullmatch(args.expected_latest):
            parser.error('--expected-latest requires a complete snapshot digest')
        result = sync(R2(), args.platform, args.input, push=args.command != 'diff',
                      allow_removals=args.allow_removals, independent=args.command == 'archive',
                      complete=args.command != 'diff', expected_latest=args.expected_latest)
    print(json.dumps(result, indent=2))
