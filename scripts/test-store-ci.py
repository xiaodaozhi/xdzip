"""Exercise the Store delivery path without a cloud identity or production writes."""
import copy
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch, Mock

import store_assets as assets
import store_github as github
import store_listing as store
import store_partner as partner
import store_publish as ci
from store_assets import digest, encode


class MemoryBucket:
    def __init__(self):
        self.data = {}
        self.writes = []

    def get(self, key):
        content = self.data.get(key)
        return content, digest(content) if content else None

    def put(self, key, data, etag=None):
        if self.get(key)[1] != etag and self.data.get(key) != data:
            raise ValueError('conflict')
        self.writes.append(key)
        self.data[key] = data


def export(platform, data):
    index = dict(schema_version=1, platform=platform, captured_languages=sorted(store.LANGUAGES),
                 assets=[dict(file=k, bytes=len(v), sha256=digest(v)) for k, v in data.items()])
    data['manifest.json'] = encode(index)
    data['SHA256SUMS.txt'] = ''.join(digest(v) + '  ' + k + '\n' for k, v in data.items()
                                     if k != 'SHA256SUMS.txt').encode()
    return data


def fixture():
    data = {}
    live = {}
    for lang in store.SOURCES:
        text = lang + '/text/'
        titles = {scene: lang + scene for scene in store.SCENES}
        data[text + 'scenes.json'] = encode(dict(language=lang, platform='windows', screenshot_captions=titles))
        for k in store.COPY.values():
            count = {'features': 10, 'keywords': 7}.get(k, 1)
            data[text + k + '.txt'] = '\n'.join(lang + str(i) for i in range(count)).encode()
        live[lang] = []
        for filename, caption in zip(store.FILES, titles.values()):
            name = store.path(lang, filename)
            png = b'\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x07\x80\0\0\x04\x38' + name.encode() + b'IEND\xaeB\x60\x82'
            data[name] = png
            live[lang].append(dict(sha256=digest(png), caption=caption))
    export('windows', data)
    managed = store.materials(data)
    listings = {}
    for code, lang in store.MAPPING.items():
        images = [dict(fileName=store.path(lang, name), description=image['caption'], imageType='Screenshot',
                       id=str(n), fileStatus='Uploaded')
                  for n, (name, image) in enumerate(zip(store.FILES, live[lang]))]
        images.append(dict(fileName='poster.png', id='5', imageType='Icon', fileStatus='Uploaded'))
        listings[code] = {'baseListing': dict(managed[lang][0], images=images, title='XDZip', devStudio='xdzip',
                                              releaseNotes='old', shortTitle='xdzip')}
    before = dict(id='11', status='Published', listings=listings, notesForCertification='Review 1.0.44.0',
                  targetPublishMode='Immediate', pricing={'priceId': 'Free'}, statusDetails={'errors': []},
                  applicationPackages=[dict(fileStatus='Uploaded', version='1.0.44.0', id='4',
                                            architecture='x64', capabilities=['runFullTrust'],
                                            languages=sorted(store.LANGUAGES))])
    return data, live, before


class Snapshot(unittest.TestCase):
    def setUp(self):
        (assets.ROOT / 'build').mkdir(exist_ok=True)
        tmp = tempfile.TemporaryDirectory(dir=assets.ROOT / 'build')
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.bucket = MemoryBucket()
        self.source = self.root / 'input'
        self.data = {'one.png': b'\x89PNG\r\n\x1a\n\0\0\0\rIHDR' + bytes(8), 'two.txt': b'v1'}

    def push(self, platform='windows', push=True):
        files = export(platform, self.data.copy())
        self.source.mkdir(exist_ok=True)
        for key, data in files.items():
            (self.source / key).write_bytes(data)
        return assets.sync(self.bucket, platform, self.source, push=push)

    def test_pin_delta_restore_and_deduplication(self):
        for platform in assets.package.PLATFORMS:
            old = self.push(platform)['snapshot']
            self.bucket.writes.clear()
            self.assertFalse(self.push(platform)['changed'])
            self.assertEqual(self.bucket.writes, [])
            self.data['two.txt'] += b'2'
            self.assertEqual(len(self.push(platform, False)['changed']), 3)
            self.assertEqual(self.bucket.writes, [])
            self.assertEqual(self.push(platform)['uploaded'], 3)
            out = self.root / platform
            assets.pull(self.bucket, platform, out, old)
            self.assertEqual((out / 'two.txt').read_bytes(), self.data['two.txt'][:-1])
            with self.assertRaises(ValueError):
                assets.pull(self.bucket, platform, out)

    def test_interrupted_or_concurrent_upload_does_not_promote(self):
        old = self.push()['snapshot']
        self.data['two.txt'] = b'updated'
        original = self.bucket.put
        def compete(key, data, etag=None):
            if key.endswith('latest.json'):
                self.bucket.data[key] = encode({'snapshot': 'c' * 64})
            original(key, data, etag)
        with patch.object(self.bucket, 'put', side_effect=OSError):
            with self.assertRaises(OSError):
                self.push()
        self.assertEqual(assets.latest(self.bucket, 'windows')[0], old)
        with patch.object(self.bucket, 'put', side_effect=compete):
            with self.assertRaisesRegex(ValueError, 'conflict'):
                self.push()
        self.assertEqual(assets.latest(self.bucket, 'windows')[0], 'c' * 64)

    def test_corruption_and_paths(self):
        self.push()
        self.bucket.data[assets.object_key('windows', digest(b'v1'))] = b'v2'
        with self.assertRaises(ValueError):
            assets.pull(self.bucket, 'windows', self.root / 'output')
        self.assertFalse((self.root / 'output').exists())
        for name in ('../oops', '/root', 'C:/x', 'a/../file', 'a\\b', 'AUX.txt'):
            with self.assertRaises(ValueError):
                assets.snapshot({'manifest.json': b'', 'SHA256SUMS.txt': b'', name: b''}, 'windows')

    def test_refuses_missing_files(self):
        self.push()
        (self.source / 'two.txt').unlink()
        del self.data['two.txt']
        with self.assertRaisesRegex(ValueError, 'disappear'):
            self.push()


class Store(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data, cls.live, cls.before = fixture()
        cls.notes = {lang: lang + ' updates' for lang in store.SOURCES}

    def plan(self, data=None, live=None):
        return store.prepare(self.before, '1.0.45.0', b'package', self.notes,
                             data or self.data, live or self.live)

    def test_no_change_and_listing_only(self):
        _, upload, _, changed = store.prepare(self.before, '1.0.44.0', None, {}, self.data, self.live)
        self.assertEqual((upload, changed), ({}, []))
        expected, upload, _, changed = self.plan()
        self.assertEqual(len(changed), 337)
        self.assertEqual(len(upload), 1)
        self.assertEqual(expected['listings']['zh-hant-hk']['baseListing']['releaseNotes'], 'zh-TW updates')
        self.assertEqual(expected['listings']['zh-hans-sg']['baseListing']['releaseNotes'], 'zh-CN updates')
        self.assertEqual(store.archive_bytes(upload), store.archive_bytes(upload))

    @patch('store_github.tracking')
    @patch('store_github.stable', return_value=('v1.0.0', 'a' * 40, '1.0.44.0'))
    def test_plan_never_writes(self, stable, tracking):
        client = Mock()
        client.app.return_value = ('11', 'existing')
        client.get.return_value = self.before
        with patch.dict(os.environ, XDZIP_STORE_PRODUCT_ID='A'*12), \
                patch('store_partner.Partner', return_value=client), \
                patch('store_partner.catalog', return_value=self.live), \
                patch('store_publish.source', return_value=('b'*64, self.data)):
            self.assertEqual(ci.publish('plan', '', '', 'latest'), (None, None))
            with self.assertRaisesRegex(ValueError, 'not owned'):
                ci.publish('listing-only', '', '', 'latest')
        tracking.assert_not_called()
        client.create.assert_not_called()
        client.update.assert_not_called()
        client.commit.assert_not_called()

    def test_blob_confirmation_and_redirect_rejection(self):
        url = 'https://test.blob.core.windows.net/content?sig=fixture'
        with patch('store_partner.request') as request:
            with self.assertRaises(ValueError):
                partner.upload('https://example.com/content?sig=fixture', b'data')
            request.assert_not_called()
            request.return_value = (201, {'Content-MD5': 'wrong'})
            with self.assertRaises(ValueError):
                partner.upload(url, b'data')
            request.side_effect = [partner.RequestFailed(), (200, {
                'Content-Length': '4', 'Content-MD5': 'jXd/OF09/siBXSD3SWAm3A=='})]
            self.assertEqual(partner.upload(url, b'data'), digest(b'data'))
            self.assertEqual(request.call_args.args[1], 'HEAD')

    def test_receipt_and_public_catalog_mismatch(self):
        with patch('store_github.run'), patch('store_github.download', return_value={
                'receipt.json': b'{"run":"123","product":"AAAAAAAAAAAA"}'}), \
                patch.dict(os.environ, XDZIP_STORE_PRODUCT_ID='A'*12):
            with self.assertRaisesRegex(ValueError, 'receipt source'):
                github.receipt({'workflow_run': {'id': 124}})
        with self.assertRaisesRegex(ValueError, 'fallback'):
            store.catalog_images({'LocalizedProperties': [{'Language': 'en-us'}]}, 'zh-TW')
        with self.assertRaisesRegex(ValueError, 'positions'):
            store.catalog_images({'LocalizedProperties': [{'Language': 'zh-tw', 'Images': []}]}, 'zh-TW')

    def test_automatic_trigger_requires_stable_opt_in(self):
        record = dict(conclusion='success', event='workflow_dispatch', run_attempt=2)
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / 'output'
            with patch.dict(os.environ, GITHUB_OUTPUT=str(output), UPSTREAM='123'), \
                    patch('store_github.run', return_value=record), \
                    patch('store_github.completed_release', return_value=False) as complete, \
                    patch('store_github.artifacts', return_value=[{'name':'store-ready-v1.0.0-2'}]), \
                    patch('store_github.download') as download:
                ci.select()
                download.assert_not_called()
                complete.return_value = True
                download.return_value = {'store-ready.json': encode({'publish': False})}
                ci.select()
                self.assertFalse(output.exists())
                download.return_value = {'store-ready.json': encode({'publish': True, 'tag': 'v1.0.0'})}
                ci.select()
                self.assertEqual(output.read_text(), 'tag=v1.0.0\nready=true\n')

    def test_one_changed_png_and_all_regional_captions(self):
        live = copy.deepcopy(self.live)
        live['fr-FR'][1]['sha256'] = 'b' * 64
        expected, upload, _, _ = self.plan(live=live)
        self.assertEqual(len(upload), 2)
        draft = dict(copy.deepcopy(expected), status='PendingCommit', id='12')
        for key in store.SOURCES['fr-FR']:
            self.assertEqual(store.shots(draft['listings'][key]['baseListing'])[1]['fileStatus'], 'PendingUpload')
        self.assertEqual(store.gate(expected, draft, '12')['differences'], 0)
        for key in ('zh-hant-hk', 'zh-hans-sg', 'fr-ca'):
            entry = draft['listings'][key]['baseListing']
            images = entry['images']
            images[0], images[1] = images[1], images[0]
            with self.assertRaises(ValueError):
                store.gate(expected, draft, '12')
            images[0], images[1] = images[1], images[0]
            images[1]['description'] = 'wrong'
            with self.assertRaises(ValueError):
                store.gate(expected, draft, '12')
            draft['listings'][key] = copy.deepcopy(expected['listings'][key])
        draft['pricing']['priceId'] = 'Other'
        with self.assertRaises(ValueError):
            store.gate(expected, draft, '12')

    def test_legacy_captions_and_conflict(self):
        name = 'en-US/text/screenshot-captions.csv'
        data = {name: ('filename,caption\n' + ''.join(f'{file},title\n' for file in store.FILES)).encode()}
        self.assertEqual(store.captions(data, 'en-US'), ['title'] * 4)
        with self.assertRaises(ValueError):
            store.captions({**self.data, **data}, 'en-US')

    @patch('store_publish.save')
    @patch('store_partner.upload', side_effect=lambda url, content: digest(content))
    def test_draft_resume_and_no_wait(self, upload, save):
        expected, files, _, _ = self.plan()
        draft = dict(copy.deepcopy(self.before), status='PendingCommit', id='12')
        staged = dict(copy.deepcopy(expected), status='PendingCommit', id='12', fileUploadUrl='hidden')
        client = Mock()
        client.app.side_effect = [('11', '')] + [('11', '12')] * 10
        client.create.return_value = '12'
        client.get.side_effect = [draft, staged, staged, staged]
        client.update.return_value = staged
        client.commit.return_value = {'status': 'CommitStarted'}
        state = {'baseline': '11'}
        self.assertEqual(ci.submit(client, state, self.before, expected, files, 'draft'), 'PendingCommit')
        client.commit.assert_not_called()
        self.assertEqual(ci.submit(client, state, self.before, expected, files, 'resume'), 'CommitStarted')
        client.status.assert_not_called()
        client.commit.assert_called_once()
        client.update.assert_called_once()
        upload.assert_called_once()
        self.assertNotIn('hidden', str(state))

    def test_foreign_draft_and_lost_http_response(self):
        client = Mock()
        client.app.return_value = ('11', '13')
        with self.assertRaises(ValueError):
            ci.submit(client, {}, self.before, {}, {}, 'publish')
        client.create.assert_not_called()
        with patch.dict('os.environ', PARTNER_CENTER_TENANT_ID=''), \
                patch.dict(partner.listing, access_token=lambda: 'test'), \
                patch('store_partner.request', side_effect=[partner.RequestFailed(), {'status': 'CommitStarted'}]) as req:
            self.assertEqual(partner.Partner('A'*12).commit('12')['status'], 'CommitStarted')
            self.assertEqual([call.args[1] if len(call.args) > 1 else 'GET' for call in req.call_args_list],
                             ['POST', 'GET'])

    def test_published_checks(self):
        state = dict(version='1.0.44.0', listing_only=True, sid='11', listings_sha256=ci.fingerprint(
            store.normalize(self.before)), public_sha256=ci.fingerprint(self.live))
        client = Mock()
        client.status.return_value = {'status': 'Published'}
        client.app.return_value = ('11', '')
        client.get.return_value = self.before
        with patch('store_partner.catalog', return_value=self.live):
            self.assertEqual(ci.verify(client, state), 'Published')
        with patch('store_partner.catalog', return_value={}):
            with self.assertRaises(ValueError):
                ci.verify(client, state)

    def test_workflow_trust(self):
        with patch('store_github.api', return_value={'repository': {'full_name': github.REPO},
                'head_repository': {'full_name': 'fork'}, 'head_branch': 'main'}):
            with self.assertRaises(ValueError):
                github.run(1, ['release.yml'])
        release = (assets.ROOT / '.github/workflows/release.yml').read_text()
        self.assertIn('needs: [resolve, store-msix, verify-public]', release)
        self.assertNotIn('PARTNER_CENTER_CLIENT_SECRET', release)


if __name__ == '__main__':
    unittest.main()
