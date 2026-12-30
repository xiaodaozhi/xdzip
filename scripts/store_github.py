"""Read only fixed GitHub workflows and digest-checked artifacts. Never execute artifact files."""
from io import BytesIO
import json
import os
import re
import subprocess
from zipfile import ZipFile

from store_assets import ROOT, StoreError, digest, require
from store_listing import package_info, PACKAGE

REPO = 'xiaodaozhi/xdzip'
PUBLISH = 'windows-store-publish.yml'
TAG = re.compile(r'v[0-9]+\.[0-9]+\.[0-9]+')
STORE_STATE = 'store-submission-receipt'


def gh(*args):
    output = subprocess.run(['gh', *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    require(output.returncode == 0, 'GitHub request failed, check workflow permissions and artifact retention')
    return output.stdout


def api(path):
    return json.loads(gh('api', f'repos/{REPO}/{path}'))


def run(run_id, workflows):
    require(re.fullmatch('[0-9]+', str(run_id)), 'Expected numeric Actions run ID')
    record = api(f'actions/runs/{run_id}')
    require(record['repository']['full_name'] == REPO and record['head_repository']['full_name'] == REPO
            and record['head_branch'] == 'main' and record['path'] in
            ['.github/workflows/' + w for w in workflows] and record['event'] in ('workflow_dispatch', 'workflow_run'),
            'Unexpected workflow, fork or branch')
    return record


def artifacts(run_id):
    return api(f'actions/runs/{run_id}/artifacts?per_page=100')['artifacts']


def download(item, limit):
    require(not item['expired'] and item['size_in_bytes'] <= limit, 'Expired or oversized artifact')
    raw = gh('api', f"repos/{REPO}/actions/artifacts/{int(item['id'])}/zip")
    require('sha256:' + digest(raw) == item['digest'], 'GitHub artifact digest mismatch')
    with ZipFile(BytesIO(raw)) as archive:
        require(sum(i.file_size for i in archive.infolist()) <= limit, 'Oversized artifact contents')
        data = {}
        for info in archive.infolist():
            if not info.is_dir():
                name = info.filename.split('/')[-1]
                require(name and name not in data, 'Duplicate artifact file')
                data[name] = archive.read(info)
        return data


def stable(tag):
    require(not tag or TAG.fullmatch(tag), 'Expected a stable vX.Y.Z tag')
    release = api('releases/tags/' + tag if tag else 'releases/latest')
    tag = release['tag_name']
    require(TAG.fullmatch(tag) and not release['draft'] and not release['prerelease']
            and release['published_at'], 'A public stable release is required')
    ref = 'refs/tags/' + tag
    revision = subprocess.check_output(['git', 'rev-parse', ref + '^{commit}'], cwd=ROOT, text=True).strip()
    subprocess.run(['git', 'merge-base', '--is-ancestor', revision, 'HEAD'], cwd=ROOT, check=True)
    info = json.loads(subprocess.check_output(['git', 'show', ref + ':VERSION.json'], cwd=ROOT))
    require(info['version'] == tag[1:] and info['channel'] == 'stable'
            and type(info['build']) is int and 1 <= info['build'] <= 65535, 'Stable tag/version mismatch')
    return tag, revision, f"1.0.{info['build']}.0"


def select_run(tag):
    runs = api('actions/workflows/release.yml/runs?branch=main&status=success&per_page=30')['workflow_runs']
    for candidate in runs:
        if any(a['name'].startswith('store-ready-' + tag + '-') for a in artifacts(candidate['id'])):
            return str(candidate['id'])
    raise StoreError('No completed Release handoff. Specify a verified Windows Store MSIX run ID')


def completed_release(run_id):
    jobs = api(f'actions/runs/{run_id}/jobs?filter=latest&per_page=100')['jobs']
    passed = {job['name'] for job in jobs if job['conclusion'] == 'success'}
    if {'verify-public', 'store-msix', 'store-ready'} <= passed:
        return True
    return {'resolve', 'recover-inputs', 'sign', 'publish', 'verify-public', 'store-ready'} <= passed


def msix(tag, revision, version, run_id, automatic=False):
    record = run(run_id, ['release.yml', 'windows-store-msix.yml'])
    require(record['event'] == 'workflow_dispatch' and record['conclusion'] == 'success',
            'Store source run did not succeed')
    integrated = record['path'].endswith('/release.yml')
    items = artifacts(run_id)
    package_run = run_id if integrated else None
    if integrated:
        require(completed_release(run_id), 'Incomplete or candidate Release')
        marker = f"store-ready-{tag}-{record['run_attempt']}"
        ready = next((a for a in items if a['name'] == marker), None)
        require(ready, 'No formal Release completion receipt')
        handoff = json.loads(download(ready, 65536)['store-ready.json'])
        require(handoff['revision'] == revision and handoff['tag'] == tag
                and (not automatic or handoff['publish'] is True), 'Release did not authorize this handoff')
        if 'msix_source_run' in handoff:
            package_run = handoff['msix_source_run']
            require(package_run != str(run_id), 'Expected an earlier MSIX source run')
            original = run(package_run, ['release.yml'])
            require(original['event'] == 'workflow_dispatch' and original['conclusion'] == 'success',
                    'Original MSIX run did not succeed')
            source_jobs = api(f'actions/runs/{package_run}/jobs?filter=latest&per_page=100')['jobs']
            require(any(j['name'] == 'store-msix' and j['conclusion'] == 'success' for j in source_jobs),
                    'Original Release has no successful Store MSIX job')
            items = artifacts(package_run)
        item = next((a for a in items if str(a['id']) == handoff['artifact_id']), None)
    else:
        require(not automatic, 'Standalone MSIX requires explicit dispatch')
        name = f"windows-store-msix-{version}-{record['run_attempt']}"
        item = next((a for a in items if a['name'] == name), None)
    require(item and re.fullmatch(r'windows-store-msix-' + re.escape(version) + '-[0-9]+', item['name']),
            'Missing versioned Store artifact')
    files = download(item, 256 * 1024**2)
    require(PACKAGE in files, 'No MSIX in handoff')
    identity = {k: os.environ.get('XDZIP_STORE_MSIX_' + k.upper()) for k in
                ('name', 'publisher', 'publisher_display_name')}
    return package_info(files, revision, version, identity, package_run)


def receipt(item):
    run_id = str(item['workflow_run']['id'])
    run(run_id, [PUBLISH])
    data = json.loads(download(item, 65536)['receipt.json'])
    require(data['run'] == run_id and data['product'] == os.environ['XDZIP_STORE_PRODUCT_ID']
            and TAG.fullmatch(data['tag']) and re.fullmatch(r'1\.0\.[0-9]+\.0', data['version'])
            and (not data.get('submitted') or str(data.get('sid', '')).isdigit()),
            'Product or receipt source mismatch')
    return data


def prior(run_id):
    run(run_id, [PUBLISH])
    matches = [x for x in artifacts(run_id) if x['name'] == STORE_STATE]
    require(len(matches) == 1, 'No unique receipt for that Store run')
    return receipt(matches[0])


def recover_unconfirmed_draft(run_id, confirmed_id=''):
    """Recover the pending ID reported by a failed Store submit job."""
    record = run(run_id, [PUBLISH])
    require(record['status'] == 'completed' and record['conclusion'] == 'failure',
            'Expected a completed failed Store publish run')
    jobs = api(f'actions/runs/{run_id}/jobs?filter=latest&per_page=100')['jobs']
    failed = [j for j in jobs if j['name'] == 'submit' and j['conclusion'] == 'failure']
    require(len(failed) == 1, 'Expected one failed submit job')
    if confirmed_id:
        require(re.fullmatch('[1-9][0-9]*', confirmed_id), 'Expected a numeric pending draft ID')
        return confirmed_id
    log = gh('api', f"repos/{REPO}/actions/jobs/{int(failed[0]['id'])}/logs").decode('utf-8')
    found = re.findall(r'^\S+ Create response lost\. Inspect pending draft ([0-9]+)\s*$',
                       log, re.MULTILINE)
    require(len(found) == 1, 'Original submit log does not identify one draft after the lost response')
    return found[0]


def issue_title(tag):
    require(TAG.fullmatch(tag), 'Invalid issue version')
    return 'Microsoft Store ' + tag + ' 发布验收'


def tracking(tag):
    title = issue_title(tag)
    rows = []
    page = 1
    while True:
        batch = api(f'issues?state=all&creator=github-actions%5Bbot%5D&per_page=100&page={page}')
        rows.extend(batch)
        if len(batch) < 100:
            break
        page += 1
    matches = [i for i in rows if i['title'] == title and i['user']['login'] == 'github-actions[bot]'
               and 'pull_request' not in i]
    require(len(matches) <= 1, 'Duplicate Store tracking issues')
    if matches:
        number = str(matches[0]['number'])
        if matches[0]['state'] == 'closed':
            gh('api', '--method', 'PATCH', f'repos/{REPO}/issues/{number}', '-f', 'state=open')
        return number
    issue = json.loads(gh('api', '--method', 'POST', f'repos/{REPO}/issues', '-f', 'title=' + title,
                          '-f', 'body=由 Windows Store CI 负责提交与验收。若运行中断，发行维护者核对草稿及运行回执后续跑。'))
    return str(int(issue['number']))


def report(state, status, close=False):
    number = int(state['issue'])
    issue = api('issues/' + str(number))
    require(issue['title'] == issue_title(state['tag']) and issue['user']['login'] == 'github-actions[bot]'
            and 'pull_request' not in issue, 'Refusing to modify an unrelated issue')
    link = f"https://github.com/{REPO}/actions/runs/{int(state['run'])}"
    message = (f"{state['tag']} / {state['version']}，提交 {state.get('sid', '尚未创建')}，{status}。"
               f"\n\n[提交运行]({link})，{state['locales']} 个地区，{state['locales'] * state.get('screenshots_per_locale', 4)} 个截图位置，"
               f"更新 {state['images']} 张宣传图。")
    if not close:
        message += '\n\n草稿或异常由发行维护者核对运行回执后续跑。'
    updates = []
    if issue['body'] != message:
        updates.extend(('-f', 'body=' + message))
    if close and issue['state'] != 'closed':
        updates.extend(('-f', 'state=closed', '-f', 'state_reason=completed'))
    if updates:
        gh('api', '--method', 'PATCH', f'repos/{REPO}/issues/{number}', *updates)
