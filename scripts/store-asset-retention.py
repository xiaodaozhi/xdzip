#!/usr/bin/env python3
"""Plan and apply expiry for platform marketing snapshots in R2."""

import argparse
from datetime import datetime, timedelta, timezone
import json
from pathlib import Path

import store_assets as assets


def apply(store, platform, plan, *, now=None):
    assets.require(isinstance(plan, dict) and plan.get('schema') == 1 and plan.get('bucket') == store.bucket
                   and plan.get('scope') == store.scope and plan.get('platform') == platform,
                   'This cleanup plan belongs to a different bucket, platform or schema')
    cutoff = assets.retention_time(plan['cutoff'])
    assets.require(cutoff <= (now or datetime.now(timezone.utc)) - timedelta(days=1),
                   'The cleanup cutoff must be at least one day old')
    retire = tuple(item['snapshot'] for item in plan['retire'])
    if not plan['retire'] and not plan['objects']:
        assets.require(assets.retention_plan(store, platform, cutoff) == plan, 'Cleanup plan is stale. Generate a fresh plan')
        return {'platform': platform, 'deleted_objects': 0, 'retired_snapshots': [], 'deleted_bytes': 0}

    with assets.write_lock(store, platform) as token:
        current = assets.retention_plan(store, platform, cutoff, retire, token=token)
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
    modes.choices['plan'].add_argument('--min-age-days', type=int, default=assets.DEFAULT_RETENTION_AGE_DAYS)
    modes.choices['plan'].add_argument('--retire', action='append', default=[], metavar='SNAPSHOT')
    modes.choices['apply'].add_argument('--plan', type=Path, required=True)
    modes.choices['unlock'].add_argument('--token', required=True, help='Only after the previous writer has stopped')
    args = parser.parse_args()
    now = datetime.now(timezone.utc)
    if args.command == 'plan' and not 1 <= args.min_age_days <= 36500:
        parser.error('--min-age-days must be between 1 and 36500')
    store = assets.R2()
    if args.command == 'plan':
        result = assets.retention_plan(store, args.platform, (now - timedelta(days=args.min_age_days)).replace(microsecond=0),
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
