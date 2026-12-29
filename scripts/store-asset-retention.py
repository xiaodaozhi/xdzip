#!/usr/bin/env python3
"""Plan and apply expiry for platform marketing snapshots in R2."""

import argparse
from datetime import datetime, timedelta, timezone
import json
from pathlib import Path
import re

import store_assets as assets


DEFAULT_AGE_DAYS = 30


def read_time(value):
    instant = datetime.fromisoformat(value)
    assets.require(instant.utcoffset() is not None, 'R2 timestamps and plan cutoffs must include a timezone')
    return instant.astimezone(timezone.utc)


def scan(store, platform, cutoff, retire=(), *, token=None):
    assets.require(platform in assets.package.PLATFORMS, 'Invalid platform in the cleanup plan')
    assets.require(len(retire) == len(set(retire)) and all(assets.HASH.fullmatch(sha) for sha in retire),
                   'Retirement requires distinct, complete snapshot digests')
    lock = assets.lock_state(store, platform)
    holder = lock[0].get('token')
    assets.require(holder == token, f'{platform} R2 writes are locked by {holder}. Check the active operation before retrying')
    latest = assets.latest(store, platform)
    manifest_prefix = f'{platform}/manifests/'
    object_prefix = f'{platform}/objects/'
    manifest_list = store.inventory(manifest_prefix)
    object_list = store.inventory(object_prefix)

    snapshots = {}
    references = set()
    for key, metadata in sorted(manifest_list.items()):
        match = re.fullmatch(re.escape(manifest_prefix) + r'([a-f0-9]{64})\.json', key)
        assets.require(match is not None, f'Unrecognized manifest key under {manifest_prefix}. Cleanup stopped')
        revision = match[1]
        _, index = assets.resolve(store, platform, revision)
        snapshots[revision] = {'key': key, **metadata}
        for entry in index['files'].values():
            blob = assets.object_key(platform, entry['sha256'])
            assets.require(object_list.get(blob, {}).get('bytes') == entry['bytes'],
                           f'Snapshot {revision} refers to a missing or incomplete object. Cleanup stopped')
            references.add(blob)

    assets.require(latest[0] is None or latest[0] in snapshots, 'The latest pointer has no readable manifest')
    newest = max((read_time(item['modified']) for item in snapshots.values()), default=None)
    protected = {revision for revision, item in snapshots.items() if read_time(item['modified']) == newest}
    if latest[0]:
        protected.add(latest[0])
    retired = []
    for revision in sorted(retire):
        assets.require(revision in snapshots, f'Snapshot {revision} is not in this platform inventory')
        assets.require(revision not in protected, f'Snapshot {revision} is current or the newest and cannot be retired')
        item = snapshots[revision]
        assets.require(read_time(item['modified']) <= cutoff, f'Snapshot {revision} has not reached the minimum age')
        retired.append({'snapshot': revision, **item})

    objects = []
    ignored = 0
    for key, item in sorted(object_list.items()):
        match = re.fullmatch(re.escape(object_prefix) + r'([a-f0-9]{2})/([a-f0-9]{64})', key)
        if not match or assets.object_key(platform, match[2]) != key:
            ignored += 1
            continue
        if key not in references and read_time(item['modified']) <= cutoff:
            objects.append({'key': key, **item})

    assets.require(assets.latest(store, platform) == latest and assets.lock_state(store, platform) == lock,
                   f'{platform} R2 state changed during inventory. Generate a fresh plan')
    return {'schema': 1, 'bucket': store.bucket, 'scope': store.scope, 'platform': platform,
            'cutoff': cutoff.isoformat(), 'latest': latest[0], 'protected_snapshots': sorted(protected),
            'inventory_sha256': assets.digest(assets.encode([latest, manifest_list, object_list])),
            'snapshot_count': len(snapshots), 'referenced_objects': len(references), 'ignored_objects': ignored,
            'retire': retired, 'objects': objects, 'bytes': sum(item['bytes'] for item in retired + objects)}


def apply(store, platform, plan, *, now=None):
    assets.require(isinstance(plan, dict) and plan.get('schema') == 1 and plan.get('bucket') == store.bucket
                   and plan.get('scope') == store.scope and plan.get('platform') == platform,
                   'This cleanup plan belongs to a different bucket, platform or schema')
    cutoff = read_time(plan['cutoff'])
    assets.require(cutoff <= (now or datetime.now(timezone.utc)) - timedelta(days=1),
                   'The cleanup cutoff must be at least one day old')
    retire = tuple(item['snapshot'] for item in plan['retire'])
    if not plan['retire'] and not plan['objects']:
        assets.require(scan(store, platform, cutoff) == plan, 'Cleanup plan is stale. Generate a fresh plan')
        return {'platform': platform, 'deleted_objects': 0, 'retired_snapshots': [], 'deleted_bytes': 0}

    with assets.write_lock(store, platform) as token:
        current = scan(store, platform, cutoff, retire, token=token)
        assets.require(current == plan, 'Cleanup plan is stale. Generate a fresh plan')
        # Apply only the verified live plan. Payloads from manifests retired here
        # become candidates on a separate preview, after the manifests are gone.
        for item in current['objects'] + current['retire']:
            store.delete_verified(item['key'])
        return {'platform': platform, 'deleted_objects': len(current['objects']),
                'retired_snapshots': list(retire), 'deleted_bytes': current['bytes']}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest='command', required=True)
    for command in ('plan', 'apply', 'unlock'):
        modes.add_parser(command).add_argument('--platform', choices=assets.package.PLATFORMS, required=True)
    modes.choices['plan'].add_argument('--min-age-days', type=int, default=DEFAULT_AGE_DAYS)
    modes.choices['plan'].add_argument('--retire', action='append', default=[], metavar='SNAPSHOT')
    modes.choices['apply'].add_argument('--plan', type=Path, required=True)
    modes.choices['unlock'].add_argument('--token', required=True, help='Only after the previous writer has stopped')
    args = parser.parse_args()
    now = datetime.now(timezone.utc)
    if args.command == 'plan' and not 1 <= args.min_age_days <= 36500:
        parser.error('--min-age-days must be between 1 and 36500')
    store = assets.R2()
    if args.command == 'plan':
        result = scan(store, args.platform, (now - timedelta(days=args.min_age_days)).replace(microsecond=0),
                      args.retire)
    elif args.command == 'apply':
        result = apply(store, args.platform, json.loads(args.plan.read_text(encoding='utf-8-sig')), now=now)
    else:
        assets.release_write_lock(store, args.platform, args.token)
        result = {'platform': args.platform, 'lock': 'released'}
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError) as error:
        raise SystemExit(str(error)) from None
    except (KeyError, TypeError) as error:
        raise SystemExit(f'Invalid R2 metadata or cleanup plan ({type(error).__name__})') from None
