"""Run on the protected main branch. Only persist non-sensitive fingerprints."""
import json
import os
from pathlib import Path
import re
import sys
import time

import store_assets as assets
import store_github as github
import store_listing as listing
import store_partner as partner
from store_assets import digest, encode, require
from store_listing import MAPPING, SOURCES

RECEIPT = Path('build/store-ci/receipt.json')
SUBMITTED_STATES = ('CommitStarted', 'PreProcessing', 'InCertification', 'Release', 'Publishing', 'Published',
                    'ReadyForPublication', 'Certification', 'PreProcessingStarted')


def fingerprint(value):
    return digest(encode(value))


def save(state):
    RECEIPT.parent.mkdir(exist_ok=True, parents=True)
    temp = RECEIPT.with_suffix('.tmp')
    temp.write_bytes(encode(state))
    temp.replace(RECEIPT)


def checks(response):
    details = response.get('statusDetails') or {}
    codes = [x.get('code', '') for x in (details.get('errors') or []) + (details.get('warnings') or [])]
    safe = [code for code in codes if re.fullmatch(r'\w{1,90}', code)]
    require(not details.get('errors') and set(codes) <= {'SalesUnsupportedWarning'},
            'Partner Center requires attention ' + ', '.join(safe))


def source(revision):
    if revision == 'keep-existing':
        return revision, {}
    store = assets.R2()
    selected, index = assets.resolve(store, 'windows', revision)
    names = ['manifest.json', 'SHA256SUMS.txt']
    files = listing.material_files(index['files'])
    for lang in SOURCES:
        names.extend(listing.path(lang, filename) for filename in files)
        names.extend(f'{lang}/text/{k}.txt' for k in listing.COPY.values())
        for filename in ('scenes.json', 'screenshot-captions.csv'):
            name = f'{lang}/text/{filename}'
            if name in index['files']:
                names.append(name)
    require(all(k in index['files'] for k in names), 'Snapshot is missing Store artwork or copy')
    data = assets.fetch(store, index, names)
    sums = data['SHA256SUMS.txt'].decode('utf-8-sig').splitlines()
    require(sorted(sums) == sorted(v['sha256'] + '  ' + name for name, v in index['files'].items()
                                   if name != 'SHA256SUMS.txt'), 'Export checksums disagree with snapshot')
    return selected, data


def guard(client, state):
    require(client.app() == (state['baseline'], state['sid']), 'Published baseline or active draft changed')


def submit(client, state, before, expected, upload, mode):
    sid = state.get('sid')
    if not sid:
        require(client.app() == (before['id'], ''), 'Conflicting Store draft')
        sid = client.create()
        require(re.fullmatch('[0-9]+', sid), 'Invalid new draft id')
        state.update(sid=sid, stage='created')
        save(state)
    guard(client, state)
    draft = client.get(sid)
    checks(draft)
    require(draft['status'] == 'PendingCommit', 'Only an uncommitted API draft can be modified')
    if state['stage'] == 'created' and listing.clone_matches(draft, before):
        guard(client, state)
        draft = client.get(sid)
        checks(draft)
        require(draft['status'] == 'PendingCommit', 'Only an uncommitted API draft can be modified')
        draft = client.update(sid, listing.update_payload(draft, before, expected))
        # A timed-out PUT can still be processing. Only poll while the exact
        # baseline clone is visible. A divergent draft goes to the strict gate.
        for delay in (5, 10, 20, 30, 30, 30):
            checks(draft)
            if draft['status'] != 'PendingCommit' or not listing.clone_matches(draft, before):
                break
            guard(client, state)
            time.sleep(delay)
            draft = client.get(sid)
        require(not listing.clone_matches(draft, before),
                'Partner Center still returns the unchanged draft after the update')
    checks(draft)
    listing.gate(expected, draft, sid)
    if state['stage'] == 'created':
        state['stage'] = 'staged'
        save(state)
    if upload:
        blob = listing.archive_bytes(upload)
        if state['stage'] == 'staged':
            guard(client, state)
            state['upload'] = partner.upload(draft['fileUploadUrl'], blob)
            state['stage'] = 'uploaded'
            save(state)
        require(state.get('upload') == digest(blob), 'Upload receipt no longer matches the intended files')
    guard(client, state)
    actual = client.get(sid)
    checks(actual)
    report = listing.gate(expected, actual, sid)
    positions = sum(len(listing.shots(x['baseListing'])) for x in expected['listings'].values())
    print(f"Verified {report['api_locales']} listings and {positions} screenshot positions, zero differences")
    if mode == 'draft':
        print('Draft verified. No certification requested.')
        return 'PendingCommit'
    guard(client, state)
    state['stage'] = 'committing'
    save(state)
    result = client.commit(sid)
    status = result['status']
    require(status in SUBMITTED_STATES, 'Commit was not confirmed. Check submission status')
    state.update(submitted=True, stage='submitted', commit_status=status)
    save(state)
    print('Submission', sid, status)
    return status


def replace_unstaged_draft(client, state, before, approved_id):
    sid = state.get('sid')
    require(re.fullmatch('[1-9][0-9]*', approved_id) and approved_id == sid
            and state['stage'] == 'created' and not state.get('upload') and not state.get('submitted')
            and not state['listing_only'] and 'replacement' not in state,
            'Replacement requires the approved, unmodified draft from the verified receipt')
    guard(client, state)
    status = client.status(sid)
    draft = client.get(sid)
    checks(status)
    checks(draft)
    require(status['status'] == draft['status'] == 'PendingCommit'
            and listing.clone_matches(draft, before),
            'Pending draft differs from the published baseline or is no longer editable')
    state['replacement'] = {
        'prior_run': state['prior_run'], 'id': sid, 'baseline': before['id'],
        'baseline_version': before['applicationPackages'][0]['version'], 'status': draft['status'],
        'draft_payload_sha256': fingerprint(listing.payload(draft)),
    }
    guard(client, state)
    save(state)
    print('Verified unchanged pending draft for replacement', sid, flush=True)
    try:
        client.delete_draft(sid)
    except partner.RequestFailed:
        # A lost response is recoverable only if the same baseline has no draft.
        if client.app() != (state['baseline'], ''):
            raise
    require(client.app() == (state['baseline'], ''), 'Pending draft did not clear after deletion')
    state.pop('sid')
    state['stage'] = 'planned'
    state['replacement']['deleted'] = True
    save(state)
    print('Partner Center confirmed the pending slot is empty', flush=True)


def publish(mode, tag, run_id, snapshot, previous=None, automatic=False, replace_id=''):
    require(mode in ('plan', 'draft', 'publish', 'resume', 'listing-only'), 'Invalid publishing mode')
    require(not automatic or mode == 'publish', 'Unexpected automatic mode')
    resume = previous is not None
    require((mode == 'resume') == resume, 'A resume must use a trusted publication receipt')
    require(not replace_id or (resume and tag == previous['tag'] and replace_id == previous.get('sid')),
            'Replacement requires the explicit tag and draft ID from the original receipt')
    client = partner.Partner(os.environ['XDZIP_STORE_PRODUCT_ID'])
    if previous:
        tag, run_id, snapshot = previous['tag'], previous['source_run'], previous['snapshot']
        sid = previous.get('sid')
        require(sid and previous['product'] == client.product, 'No owned draft to resume')
        status = previous.get('commit_status') if previous.get('submitted') else None
        if status is None:
            status = client.status(sid)['status']
        if status != 'PendingCommit':
            print('Existing submission', sid, status)
            require(not status.endswith(('Failed', 'Canceled', 'Cancelled')), 'Resolve failed submission first')
            if previous['stage'] in ('committing', 'submitted'):
                require(status in SUBMITTED_STATES, 'Commit was not confirmed. Check submission status')
                state = dict(previous, submitted=True, stage='submitted', commit_status=status,
                             run=os.environ['GITHUB_RUN_ID'])
                save(state)
                return state, status
            raise assets.StoreError('Draft no longer pending')
    baseline, pending = client.app()
    if previous:
        require(previous['baseline'] == baseline and pending == sid and not previous.get('submitted'),
                'Cannot resume a replaced or submitted draft')
        if previous['stage'] == 'planned':
            draft = client.get(sid)
            checks(draft)
            require(draft['status'] == 'PendingCommit' and listing.clone_matches(draft, client.get(baseline)),
                    'Recovered draft is not an untouched clone of the published baseline')
    elif pending and mode != 'plan':
        raise assets.StoreError('Existing submission ' + pending + ' is not owned by this run. Use resume with its run ID')
    tag, revision, version = github.stable(tag)
    before = client.get(baseline)
    checks(before)
    current = before['applicationPackages'][0]['version']
    print('Release', tag, revision, version, 'Store', current, 'pending', pending or 'none')
    only = previous['listing_only'] if resume else mode == 'listing-only'
    preview = mode == 'plan' and version == current
    if preview and run_id:
        github.msix(tag, revision, version, run_id)
    package, notes = None, {}
    if not only and not preview:
        if current == version:
            print('Already published. Use listing-only for artwork/copy changes.')
            return None, None
        require(listing.build_number(version) > listing.build_number(current), 'Release is older than the Store')
        run_id = run_id or github.select_run(tag)
        package = github.msix(tag, revision, version, run_id, automatic)
        notes = listing.release_notes(tag)
    else:
        run_id = ''
    selected, data = source(snapshot)
    live = partner.catalog(client.product)
    expected, upload, public, changed = listing.prepare(before, version, package, notes, data, live)
    state = dict(tag=tag, source_run=run_id, revision=revision, version=version, snapshot=selected,
                 product=client.product, baseline=baseline, package_sha256=digest(package) if package else '',
                 listing_only=only, listings_sha256=fingerprint(listing.normalize(expected)),
                 public_sha256=fingerprint(public), plan_sha256=fingerprint(listing.payload(expected)),
                 images=len(upload) - int(bool(package)), locales=len(MAPPING), changed=len(changed),
                 screenshots_per_locale=len(listing.catalog_files(public)))
    print('Plan', json.dumps({k: state[k] for k in ('snapshot', 'locales', 'images', 'changed', 'package_sha256')}))
    print('Changed screenshots:', ', '.join(n for n in upload if n.endswith('.png')) or 'none')
    if mode == 'plan' or not (changed or upload):
        if mode == 'plan':
            print('Read-only plan. No Partner Center changes.')
        return None, None
    if resume:
        require(all(previous.get(k, 4 if k == 'screenshots_per_locale' else None) == value for k, value in state.items()), 'Pinned submission plan changed')
        state = dict(previous)
        if state['stage'] == 'planned':
            state['stage'] = 'created'
    else:
        state.update(stage='planned', issue=github.tracking(tag))
    if replace_id:
        state['prior_run'] = state['run']
    state['run'] = os.environ['GITHUB_RUN_ID']
    save(state)
    try:
        if replace_id:
            replace_unstaged_draft(client, state, before, replace_id)
        result = submit(client, state, before, expected, upload, mode)
    except Exception:
        github.report(state, '提交未确认，维护者请核对草稿状态和失败阶段后再续跑')
        raise
    return state, result


def inspect_draft(state):
    client = partner.Partner(os.environ['XDZIP_STORE_PRODUCT_ID'])
    sid = state.get('sid', '')
    require(state['product'] == client.product and re.fullmatch('[0-9]+', sid),
            'No owned draft to inspect')
    baseline, pending = client.app()
    require(baseline == state['baseline'] and pending == sid, 'Published baseline or pending draft changed')
    draft = client.get(sid)
    published = client.get(baseline)
    status = client.status(sid)

    def code(value):
        return value if isinstance(value, str) and re.fullmatch('[A-Za-z][A-Za-z0-9_.-]{0,89}', value) else None

    def details(value):
        report = value.get('statusDetails') or {}
        return {key: [code(row.get('code')) for row in report.get(key, []) or []]
                for key in ('errors', 'warnings')}

    def version(value):
        return value if isinstance(value, str) and re.fullmatch(r'[0-9]+(\.[0-9]+){3}', value) else None

    print(json.dumps({
        'tag': state['tag'], 'submission': sid, 'receipt_stage': code(state['stage']),
        'upload_receipt': bool(state.get('upload')), 'draft_status': code(draft.get('status')),
        'api_status': code(status.get('status')), 'draft_details': details(draft),
        'api_details': details(status), 'matches_published_baseline': listing.clone_matches(draft, published),
        'packages': [{'version': version(row.get('version')), 'file_status': code(row.get('fileStatus'))}
                     for row in draft['applicationPackages']],
    }, sort_keys=True))


def verify(client, state):
    sid = state['sid']
    status = client.status(sid)
    checks(status)
    current = status['status']
    require(re.fullmatch('[A-Za-z]+', current) and not current.endswith(('Failed', 'Canceled', 'Cancelled')),
            'Certification failed or cancelled')
    if current != 'Published':
        return current
    actual = client.get(sid)
    checks(actual)
    require(client.app()[0] == sid and actual['status'] == 'Published' and len(actual['applicationPackages']) == 1,
            'Not the current published submission')
    package = actual['applicationPackages'][0]
    require(package['version'] == state['version'] and package['fileStatus'] == 'Uploaded'
            and package['architecture'].lower() == 'x64' and 'runFullTrust' in package['capabilities']
            and set(package['languages']) == listing.LANGUAGES and (state['listing_only'] or
            package['fileName'] == f"xdzip-windows-x64-{state['version']}.msix"), 'Wrong published package')
    require(set(actual['listings']) == set(MAPPING) and
            fingerprint(listing.normalize(actual, published=True)) == state['listings_sha256'],
            'Published settings or listings differ from the verified submission')
    require(fingerprint(partner.catalog(client.product)) == state['public_sha256'],
            'Public screenshots, order or captions have not converged')
    return current


def select():
    # This job has no environment credentials. Only an opt-in final job on a stable Release can hand off.
    upstream = os.environ.get('UPSTREAM', '')
    if upstream:
        record = github.run(upstream, ['release.yml'])
        if (record['conclusion'] != 'success' or record['event'] != 'workflow_dispatch'
                or not github.completed_release(upstream)):
            return
        suffix = '-' + str(record['run_attempt'])
        markers = [i for i in github.artifacts(upstream) if i['name'].startswith('store-ready-v')
                   and i['name'].endswith(suffix)]
        if not markers:
            return
        require(len(markers) == 1, 'Ambiguous Release handoff')
        marker = json.loads(github.download(markers[0], 65536)['store-ready.json'])
        if marker['publish'] is not True:
            return
        tag = marker['tag']
        require(github.TAG.fullmatch(tag), 'Invalid release handoff tag')
        with open(os.environ['GITHUB_OUTPUT'], 'a') as out:
            print('tag=' + tag, file=out)
    with open(os.environ['GITHUB_OUTPUT'], 'a') as out:
        print('ready=true', file=out)


def main(action):
    require(os.environ['GITHUB_REPOSITORY'] == github.REPO and os.environ['GITHUB_REF'] == 'refs/heads/main',
            'Run Store workflows on the official main branch')
    if action == 'select':
        return select()
    if action == 'verify':
        run = os.environ.get('STORE_RUN', '')
        require(run, 'Specify the Store publish run ID')
        state = github.prior(run)
        require(state.get('submitted'), 'This run stopped before certification')
        status = verify(partner.Partner(state['product']), state)
        print(state['sid'], status)
        if status == 'Published':
            count = state.get('screenshots_per_locale', 4)
            print(f'Published package, regional listings and {len(SOURCES)*count} public screenshots verified')
        return
    require(action == 'publish', 'Unknown action')
    mode = os.environ.get('STORE_MODE') or 'plan'
    if mode == 'inspect':
        require(os.environ['GITHUB_EVENT_NAME'] == 'workflow_dispatch', 'Inspect requires manual dispatch')
        require(os.environ.get('STORE_RUN'), 'Specify the Store publish run ID')
        return inspect_draft(github.prior(os.environ['STORE_RUN']))
    confirmed = os.environ.get('STORE_PENDING_DRAFT', '')
    replace_id = ''
    if mode == 'replace-draft':
        require(os.environ['GITHUB_EVENT_NAME'] == 'workflow_dispatch' and confirmed
                and os.environ.get('STORE_RUN') and os.environ.get('STORE_TAG'),
                'Replacement requires manual dispatch with a prior run, tag and pending draft ID')
        replace_id, confirmed = confirmed, ''
        mode = 'resume'
    prior = github.prior(os.environ['STORE_RUN']) if mode == 'resume' else None
    unconfirmed = prior and prior['stage'] == 'planned' and not prior.get('sid')
    require(not confirmed or (os.environ['GITHUB_EVENT_NAME'] == 'workflow_dispatch' and unconfirmed),
            'An explicit draft ID requires manual resume of a plan without a recorded draft')
    if unconfirmed:
        prior['sid'] = github.recover_unconfirmed_draft(os.environ['STORE_RUN'], confirmed)
    state, status = publish(mode, os.environ.get('STORE_TAG', ''), os.environ.get('SOURCE_RUN', ''),
                            os.environ.get('STORE_SNAPSHOT') or 'latest', prior,
                            os.environ['GITHUB_EVENT_NAME'] == 'workflow_run', replace_id)
    if state:
        require(re.fullmatch('[A-Za-z]+', status), 'Unexpected API status')
        if state.get('submitted'):
            require(status in SUBMITTED_STATES, 'Commit was not confirmed. Check submission status')
            github.report(state, f'{status}，微软已受理送审，Microsoft Store 交付成功', close=True)
        else:
            github.report(state, status)


if __name__ == '__main__':
    try:
        main(sys.argv[1])
    except (assets.StoreError, partner.RequestFailed) as exc:
        raise SystemExit(str(exc)) from None
    except Exception as exc:
        raise SystemExit('Store workflow failed: ' + type(exc).__name__) from None
