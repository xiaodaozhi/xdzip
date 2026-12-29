"""Optional private R2 mirror of reviewed, unmodified dependency inputs only."""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, replace
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import re
import shutil
import tempfile
import time
import tomllib

ROOT = Path(__file__).resolve().parents[1]
PREFIX = 'ci-cache'
BUCKET = 'xdzip-assets'
MIB = 1024 * 1024
STAGE = ROOT / 'build/ci-r2-fill'
INCOMING = ROOT / 'build/ci-r2-incoming'
READ_HITS = ROOT / 'build/ci-r2-read-hits.txt'


class Unavailable(Exception):
    """An optional transport failure. Upstream still owns mandatory verification."""


class Missing(Exception):
    pass


class Exists(Exception):
    pass


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':')).encode()


@dataclass(frozen=True)
class Pin:
    kind: str
    version: str
    url: str
    sha256: str
    path: Path
    limit: int

    def __post_init__(self):
        if not re.fullmatch('[0-9a-f]{64}', self.sha256) or not 0 < self.limit <= (768 if self.kind == 'qt-sdk' else 256) * MIB:
            raise ValueError('Invalid cache digest or bound')
        if not re.fullmatch('[A-Za-z0-9_+.-]+', self.path.name) or '..' in self.path.name:
            raise ValueError('Unsafe cache name')

    @property
    def identity(self):
        return dict(schema=1, kind=self.kind, version=self.version, url=self.url, sha256=self.sha256)

    @property
    def manifest(self):
        return PREFIX + '/manifests/' + hashlib.sha256(encode(self.identity)).hexdigest()

    @property
    def blob(self):
        return PREFIX + '/sha256/' + self.sha256


def pins(scope, root=ROOT):
    if scope.startswith('sdk-'):
        from qt_sdk import locked
        yield from locked(scope[4:])[1]
        return
    if scope == 'licenses':
        from runtime_attribution import check_license_source
        config = json.loads((root / 'scripts/qt-license-sources.json').read_bytes())
        for item in config['licenses']:
            check_license_source(item)
            name = item['id']
            if not re.fullmatch('[A-Za-z0-9_+.-]+', name):
                raise ValueError('Unsafe license name')
            yield Pin('license', config['qt_version'], item['url'], item['sha256'],
                      root / 'build/review/qt-license-cache' / (name + '.txt'), MIB)
        return
    if scope != 'native':
        raise ValueError('Unknown cache scope')
    config = json.loads((root / 'scripts/corresponding-sources.json').read_bytes())
    version = config['qt_version']
    for item in config['archives']:
        module = item['module']
        name = f'{module}-everywhere-src-{version}.tar.xz'
        if (not re.fullmatch('qt[a-z]+', module) or not re.fullmatch(r'\d+\.\d+\.\d+', version)
                or item['file'] != name or item['url'] !=
                f"https://download.qt.io/archive/qt/{version.rsplit('.', 1)[0]}/{version}/submodules/{name}"):
            raise ValueError('Unexpected Qt source')
        yield Pin('qt-source', version, item['url'], item['sha256'], root / 'build/source-cache' / name, 256 * MIB)
    cargo = Path(os.getenv('CARGO_HOME') or Path.home() / '.cargo')
    if not cargo.is_absolute() or '..' in cargo.parts:
        raise ValueError('Expected absolute Cargo home')
    registry = cargo / 'registry/cache/index.crates.io-1949cf8c6b5b557f'
    for item in tomllib.loads((root / 'Cargo.lock').read_text(encoding='utf-8'))['package']:
        if item.get('source') != 'registry+https://github.com/rust-lang/crates.io-index':
            continue
        name, version = item['name'], item['version']
        if not re.fullmatch('[a-zA-Z0-9_-]+', name) or not re.fullmatch('[a-zA-Z0-9.+_-]+', version):
            raise ValueError('Unsafe crate name or version')
        filename = f'{name}-{version}.crate'
        yield Pin('crate', version, f'https://static.crates.io/crates/{name}/{filename}',
                  item['checksum'], registry / filename, 32 * MIB)


class Mirror:
    """No discovery, listing, overwrite, redirect to a configurable host or delete."""
    def __init__(self, client, seed, budget):
        self.client = client
        self.seed = seed
        self.deadline = time.monotonic() + budget

    def transfer(self, key, *, body=None, limit=0, output=None):
        if not re.fullmatch(re.escape(PREFIX) + r'/(?:manifests|sha256)/[a-f0-9]{64}', key):
            raise ValueError('Unexpected dependency object key')
        if body is not None and not self.seed:
            raise PermissionError('Read-only dependency client')
        from botocore.exceptions import ClientError, BotoCoreError
        for attempt in range(3):
            if time.monotonic() >= self.deadline:
                break
            try:
                if body is not None:
                    body.seek(0)
                    self.client.put_object(Bucket=BUCKET, Key=key, IfNoneMatch='*', Body=body)
                    return
                response = self.client.get_object(Bucket=BUCKET, Key=key)
                stream = response['Body']
                try:
                    length = response['ContentLength']
                    if not 0 < length <= limit:
                        raise ValueError('Cache object outside size limit')
                    output.seek(0)
                    output.truncate()
                    while chunk := stream.read(256 * 1024):
                        if time.monotonic() >= self.deadline:
                            raise Unavailable
                        if output.tell() + len(chunk) > length:
                            raise ValueError('Cache object overflow')
                        output.write(chunk)
                    if output.tell() != length:
                        raise ValueError('Truncated dependency')
                    return
                finally:
                    stream.close()
            except ClientError as error:
                code = error.response['ResponseMetadata']['HTTPStatusCode']
                if code == 404 and body is None:
                    raise Missing from None
                if code == 412 and body is not None:
                    raise Exists from None
                if code not in (408, 409, 429, 500, 502, 503, 504):
                    raise Unavailable from None
            except (BotoCoreError, TimeoutError, ConnectionError):
                pass
            if attempt < 2 and time.monotonic() + 2 ** attempt < self.deadline:
                time.sleep(2 ** attempt)
            else:
                break
        raise Unavailable

    def manifest_size(self, pin):
        raw = io.BytesIO()
        self.transfer(pin.manifest, limit=4096, output=raw)
        data = raw.getvalue()
        try:
            size = json.loads(data)['bytes']
        except (KeyError, TypeError, RecursionError, ValueError):
            raise ValueError('Malformed dependency manifest') from None
        if (type(size) is not int or not 0 < size <= pin.limit
                or (pin.kind == 'qt-sdk' and size != pin.limit)
                or data != encode(dict(pin.identity, bytes=size))):
            raise ValueError('Dependency manifest does not match reviewed pin')
        return size

    def restore(self, pin):
        size = self.manifest_size(pin)
        pin.path.parent.mkdir(exist_ok=True, parents=True)
        with tempfile.TemporaryDirectory(dir=pin.path.parent) as directory:
            temp = Path(directory) / 'verified'
            with temp.open('w+b') as stream:
                try:
                    self.transfer(pin.blob, limit=size, output=stream)
                except Missing:
                    raise ValueError('Manifest points to missing content') from None
                validate(pin, stream, size)
            temp.replace(pin.path)
        return size

    def publish(self, pin, *, verify_existing=True):
        if not self.seed:
            raise PermissionError('Read-only dependency client')
        with pin.path.open('rb') as source:
            size = validate(pin, source)
            try:
                previous = self.manifest_size(pin)
            except Missing:
                previous = None
            if previous is not None:
                if previous != size:
                    raise ValueError('Conflicting dependency size')
                if verify_existing:
                    with tempfile.TemporaryFile() as existing:
                        self.transfer(pin.blob, limit=size, output=existing)
                        validate(pin, existing, size)
                return 'existing', size
            try:
                self.transfer(pin.blob, body=source)
                state = 'seeded'
            except Exists:
                # A concurrent writer may have won. Never bless unchecked bytes.
                with tempfile.TemporaryFile() as existing:
                    self.transfer(pin.blob, limit=size, output=existing)
                    validate(pin, existing, size)
                state = 'existing'
        try:
            self.transfer(pin.manifest, body=io.BytesIO(encode(dict(pin.identity, bytes=size))))
        except Exists:
            if self.manifest_size(pin) != size:
                raise ValueError('Conflicting dependency manifest')
        return state, size


def validate(pin, stream, expected=None):
    stream.seek(0)
    digest = hashlib.sha256()
    while block := stream.read(256 * 1024):
        if stream.tell() > pin.limit:
            raise ValueError('Oversize dependency')
        digest.update(block)
    if pin.kind == 'qt-sdk' and stream.tell() != pin.limit:
        raise ValueError('Incorrect Qt archive size')
    if not stream.tell() or (expected is not None and expected != stream.tell()) or digest.hexdigest() != pin.sha256:
        raise ValueError('Dependency size or SHA-256 mismatch for ' + pin.path.name)
    return stream.tell()


def check_local_path(path):
    for part in (path, *path.parents):
        if part.is_symlink() or (hasattr(part, 'is_junction') and part.is_junction()):
            raise ValueError('Linked dependency path')
    if path.exists() and not path.is_file():
        raise ValueError('Unexpected dependency path')


def stage_inputs(items, destination=STAGE, read_hits=None):
    for pin in items:
        if read_hits and pin.sha256 in read_hits:
            continue
        check_local_path(pin.path)
        if not pin.path.is_file():
            continue
        with pin.path.open('rb') as source:
            validate(pin, source)
            target = destination / pin.sha256
            target.parent.mkdir(exist_ok=True, parents=True)
            check_local_path(target)
            source.seek(0)
            with target.open('wb') as output:
                shutil.copyfileobj(source, output)


def process(mirror, pin, *, optional=False):
    path = pin.path
    check_local_path(path)
    try:
        if mirror.seed:
            return mirror.publish(pin, verify_existing=not optional) if path.is_file() else ('absent-local', 0)
        if path.is_file():
            with path.open('rb') as local:
                return 'local', validate(pin, local)
        return 'hit', mirror.restore(pin)
    except (Unavailable, Missing) as error:
        if mirror.seed and not optional:
            raise ValueError('Dependency seeding failed for ' + path.name) from None
        return ('miss' if isinstance(error, Missing) else 'unavailable'), 0


def connect(mode):
    if mode == 'seed' and os.environ.get('GITHUB_ACTIONS') and not (
        os.environ.get('GITHUB_EVENT_NAME') == 'workflow_dispatch'
        and os.environ.get('GITHUB_WORKFLOW_REF') ==
        'xiaodaozhi/xdzip/.github/workflows/dependency-cache.yml@refs/heads/main'
    ):
        raise ValueError('Seeding is separate from release runners')
    if mode == 'fill' and not (
        os.environ.get('GITHUB_ACTIONS') == 'true'
        and os.environ.get('GITHUB_EVENT_NAME') == 'workflow_dispatch'
        and os.environ.get('GITHUB_WORKFLOW_REF') ==
        'xiaodaozhi/xdzip/.github/workflows/release.yml@refs/heads/main'
    ):
        raise ValueError('Automatic fill requires a trusted main release dispatch')
    role = 'SEED' if mode == 'fill' else mode.upper()
    account = os.getenv('XDZIP_CI_R2_ACCOUNT', '')
    key = os.getenv(f'XDZIP_CI_R2_{role}_KEY')
    secret = os.getenv(f'XDZIP_CI_R2_{role}_SECRET')
    if not key or not secret or not account:
        return None
    if not re.fullmatch('[0-9a-f]{32}', account):
        raise ValueError('Invalid cache account')
    from botocore.config import Config
    from botocore.session import Session
    # Explicit keys and endpoint. Never fall through to a developer's AWS profile.
    os.environ['AWS_CONFIG_FILE'] = os.environ['AWS_SHARED_CREDENTIALS_FILE'] = os.devnull
    client = Session().create_client('s3', region_name='auto',
        endpoint_url=f'https://{account}.r2.cloudflarestorage.com',
        aws_access_key_id=key, aws_secret_access_key=secret,
        config=Config(signature_version='s3v4', s3={'addressing_style': 'path'},
                      connect_timeout=3, read_timeout=10, retries={'total_max_attempts': 1},
                      request_checksum_calculation='when_required', response_checksum_validation='when_required'))
    return Mirror(client, mode in ('seed', 'fill'), 900 if mode in ('seed', 'fill') else 90)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--mode', choices=['off', 'read', 'seed', 'stage', 'fill'], default='off')
    parser.add_argument('--scope', choices=['licenses', 'native', 'sdk-linux', 'sdk-mac', 'sdk-windows'], required=True)
    parser.add_argument('--with-qt', action='store_true', help='Include current host SDK in native read budget')
    args = parser.parse_args(argv)
    if args.with_qt and (args.mode, args.scope) not in (('read', 'native'), ('fill', 'native'), ('stage', 'native')):
        parser.error('--with-qt only applies to native reads, staging and fills')
    if args.mode == 'seed' and os.environ.get('GITHUB_ACTIONS') and args.scope != 'licenses':
        parser.error('Actions seeding is limited to pinned licenses')
    if args.mode == 'stage':
        hits = set(READ_HITS.read_text(encoding='ascii').splitlines()) if READ_HITS.is_file() else set()
        stage_inputs(pins(args.scope), read_hits=hits)
        if args.with_qt and not os.getenv('XDZIP_PINNED_QT'):
            host = {'Linux': 'linux', 'Windows': 'windows', 'Darwin': 'mac'}[platform.system()]
            stage_inputs(pins('sdk-' + host), read_hits=hits)
        return
    mirror = connect(args.mode) if args.mode != 'off' else None
    if mirror is None:
        status = {'off': 'disabled', 'seed': 'failed', 'read': 'unconfigured', 'fill': 'unconfigured'}[args.mode]
        print(json.dumps(dict(scope=args.scope, mode=args.mode, os=platform.system(),
                              arch=platform.machine(), status=status), sort_keys=True))
        if args.mode == 'seed':
            raise ValueError('Dedicated seed credentials required')
        return
    if args.with_qt:
        host = {'Linux': 'linux', 'Windows': 'windows', 'Darwin': 'mac'}[platform.system()]
        process_scope(mirror, 'sdk-' + host, args.mode)
    process_scope(mirror, args.scope, args.mode)


def process_scope(mirror, scope, mode):
    start = time.monotonic()
    report = dict(scope=scope, mode=mode, os=platform.system(), arch=platform.machine(), status='failed')
    counts, sizes = Counter(), Counter()
    try:
        items = list(pins(scope))
        if mode == 'fill':
            staged = []
            for pin in items:
                paths = sorted(INCOMING.glob(f'dependency-fill-*/{pin.sha256}'))
                for path in paths:
                    check_local_path(path)
                    with path.open('rb') as source:
                        validate(pin, source)
                if paths:
                    staged.append(replace(pin, path=paths[0]))
            items = staged
        if len({p.path for p in items}) != len(items):
            raise ValueError('Duplicate dependency destinations')
        hits = []
        with ThreadPoolExecutor(max_workers=6) as pool:
            results = pool.map(lambda p: process(mirror, p, optional=(mode == 'fill')), items)
            for pin, (status, size) in zip(items, results, strict=True):
                counts[status] += 1
                sizes[status] += size
                if status == 'hit':
                    hits.append(pin.sha256)
        if hits and os.getenv('GITHUB_ACTIONS') == 'true':
            READ_HITS.parent.mkdir(exist_ok=True, parents=True)
            with READ_HITS.open('a', encoding='ascii') as out:
                out.writelines(sha + '\n' for sha in hits)
        if (mode == 'read' and scope.startswith('sdk-') and os.getenv('GITHUB_ENV')
                and counts['local'] + counts['hit'] == len(items) > 0):
            with open(os.environ['GITHUB_ENV'], 'a', encoding='utf-8') as env:
                print('XDZIP_PINNED_QT=' + scope[4:], file=env)
        report['status'] = 'complete'
    finally:
        lookups = counts['hit'] + counts['miss'] + counts['unavailable']
        print(json.dumps(dict(report, counts=counts, bytes_by_result=sizes,
                              hit_ratio=round(counts['hit']/lookups, 4) if lookups else None,
                              seconds=round(time.monotonic()-start, 3)), sort_keys=True))


if __name__ == '__main__':
    main()
