"""Exercise the Store delivery path without a cloud identity or production writes."""
import json
import base64
import copy
from io import BytesIO
from datetime import datetime, timedelta, timezone
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch, Mock, MagicMock

import store_assets as assets
import store_github as github
import store_listing as store
import store_partner as partner
import store_publish as ci
from store_assets import digest, encode

bootstrap = runpy.run_path(str(assets.ROOT / 'scripts/store-bootstrap.py'))
retention = runpy.run_path(str(assets.ROOT / 'scripts/store-asset-retention.py'))


class MemoryBucket:
    def __init__(self):
        self.bucket = 'xdzip-assets'
        self.scope = 'test-scope'
        self.data = {}
        self.modified = {}
        self.clock = datetime.now(timezone.utc)
        self.writes = []
        self.deletes = []

    def get(self, key):
        content = self.data.get(key)
        return content, digest(content) if content is not None else None

    def put(self, key, data, etag=None):
        if self.get(key)[1] != etag and self.data.get(key) != data:
            raise ValueError('conflict')
        self.writes.append(key)
        self.data[key] = data
        self.modified[key] = self.clock

    def inventory(self, prefix):
        return {key: {'etag': digest(content), 'bytes': len(content),
                      'modified': self.modified.get(key, self.clock).isoformat()}
                for key, content in self.data.items() if key.startswith(prefix)}

    def delete_verified(self, key):
        self.deletes.append(key)
        del self.data[key]

    @property
    def asset_writes(self):
        return [key for key in self.writes if not key.endswith('/write-lock.json')]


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
                  applicationPackages=[dict(fileName='old.msix', fileStatus='Uploaded', version='1.0.44.0', id='4',
                                            architecture='x64', capabilities=['runFullTrust'],
                                            languages=sorted(store.LANGUAGES))])
    return data, live, before


def eight_scene_export(data):
    result = {name: value for name, value in data.items() if name not in ('manifest.json', 'SHA256SUMS.txt')}
    for lang in store.SOURCES:
        name = lang + '/text/scenes.json'
        captions = json.loads(result[name])
        for scene, filename in zip(store.PUBLICATION_SCENES[4:], store.PUBLICATION_FILES[4:]):
            captions['screenshot_captions'][scene] = lang + scene
            file = store.path(lang, filename)
            result[file] = b'\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x07\x80\0\0\x04\x38' + file.encode() + b'IEND\xaeB\x60\x82'
        result[name] = encode(captions)
    return export('windows', result)


class EightScenePublication(unittest.TestCase):
    def setUp(self):
        self.old, self.live, self.before = fixture()
        self.new = eight_scene_export(self.old)

    def test_grow_from_four_to_eight_without_deleting_brand_art(self):
        expected, upload, catalog, changed = store.prepare(self.before, '1.0.44.0', None, {}, self.new, self.live)
        self.assertEqual(len(changed), 337)
        self.assertEqual(len(upload), 40)
        self.assertEqual(len(store.catalog_files(catalog)), 8)
        for code, lang in store.MAPPING.items():
            base = expected['listings'][code]['baseListing']
            self.assertEqual([i['fileName'] for i in store.shots(base)], [store.path(lang,f) for f in store.PUBLICATION_FILES])
            self.assertEqual([i['fileStatus'] for i in store.shots(base)], ['Uploaded']*4 + ['PendingUpload']*4)
            self.assertEqual([i for i in base['images'] if i['imageType']=='Icon'], [i for i in self.before['listings'][code]['baseListing']['images'] if i['imageType']=='Icon'])
        draft = dict(copy.deepcopy(expected), status='PendingCommit', id='12')
        self.assertEqual(store.gate(expected, draft, '12')['differences'], 0)
        bad = draft['listings']['zh-hans-sg']['baseListing']['images']; bad[6],bad[7]=bad[7],bad[6]
        with self.assertRaises(ValueError): store.gate(expected,draft,'12')
        published = dict(copy.deepcopy(expected),status='Published',id='12')
        for entry in published['listings'].values():
            for image in entry['baseListing']['images']: image['fileStatus']='Uploaded'
        _, upload, _, changed = store.prepare(published,'1.0.44.0',None,{},self.new,catalog)
        self.assertEqual((upload,changed),({},[]))
        with self.assertRaisesRegex(ValueError,'remove'): store.prepare(published,'1.0.44.0',None,{},self.old,catalog)

    def test_missing_mixed_and_wrong_scene_rejected(self):
        data=dict(self.new); del data[store.path('zh-CN',store.PUBLICATION_FILES[-1])]
        with self.assertRaises(ValueError): store.material_files(data)
        data=dict(self.new); data[store.path('zh-CN','08-wrong-1920x1080.png')]=data.pop(store.path('zh-CN',store.PUBLICATION_FILES[-1]))
        with self.assertRaises(ValueError): store.material_files(data)
        catalog=copy.deepcopy(self.live); catalog['zh-CN'] += catalog['zh-CN']
        with self.assertRaises(ValueError): store.catalog_files(catalog)

    def test_eight_public_catalog_and_bootstrap(self):
        entries=[dict(ImagePurpose='Screenshot',ImagePositionInfo=f'Desktop/{n}',Caption=str(n),UnscaledImageSHA256Hash=base64.b64encode(bytes([n])*32).decode()) for n in range(8)]
        catalog=store.catalog_images({'LocalizedProperties':[{'Language':'en-US','Images':entries[::-1]}]},'en-US')
        self.assertEqual([i['caption'] for i in catalog],[str(n) for n in range(8)])
        _,_,live,_=store.prepare(self.before,'1.0.44.0',None,{},self.new,self.live)
        images={store.path(lang,f): self.new[store.path(lang,f)] for lang in store.SOURCES for f in store.PUBLICATION_FILES}
        recovered=bootstrap['export_data']('11',bootstrap['published_copy'](self.before),live,images)
        self.assertEqual(len(store.material_files(recovered)),8)
        self.assertEqual(len(recovered),142)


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
            self.assertEqual(self.bucket.asset_writes, [])
            self.bucket.writes.clear()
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

    def test_archive_reuses_objects_and_never_advances_latest(self):
        first = self.push()['snapshot']
        self.data['two.txt'] = b'next independent snapshot'
        files = export('windows', self.data.copy())
        for key, data in files.items():
            (self.source / key).write_bytes(data)
        second = assets.sync(self.bucket, 'windows', self.source, push=True, independent=True)['snapshot']
        self.assertNotEqual(first, second)
        self.assertEqual(assets.latest(self.bucket, 'windows')[0], first)
        self.assertEqual(assets.sync(self.bucket, 'windows', self.source, push=True, independent=True)['uploaded'], 0)
        with assets.write_lock(self.bucket, 'windows'):
            with self.assertRaisesRegex(ValueError, 'locked'):
                assets.sync(self.bucket, 'windows', self.source, push=True, independent=True)


class CompleteMaterials(unittest.TestCase):
    def setUp(self):
        (assets.ROOT / 'build').mkdir(exist_ok=True)
        tmp = tempfile.TemporaryDirectory(dir=assets.ROOT / 'build')
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.bucket = MemoryBucket()

    def materials(self, platform):
        png = b'\x89PNG\r\n\x1a\n\0\0\0\rIHDR' + bytes(8)
        return {name: png if name.endswith('.png') else b'Store copy'
                for name in assets.package.required_materials(platform)}

    def stage(self, folder, platform, files):
        output = self.root / folder
        for name, data in export(platform, files.copy()).items():
            file = output / name
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(data)
        return output

    def test_prepare_preserves_reviewed_assets_and_requires_branding_and_backgrounds(self):
        files = self.materials('windows')
        artwork = {name: data for name, data in files.items() if assets.package.is_support_artwork(name)}
        reviewed = self.stage('review', 'windows', {name: blob for name, blob in files.items() if name not in artwork})
        with self.assertRaisesRegex(ValueError, 'Incomplete windows'):
            assets.sync(self.bucket, 'windows', reviewed, push=True, complete=True)
        self.assertEqual(self.bucket.writes, [])
        extra = self.stage('artwork', 'windows', artwork)
        output = self.root / 'complete'
        result = assets.package.prepare(reviewed, extra, 'windows', output)
        self.assertEqual(result['added_artwork'], 260)
        saved, manifest, _ = assets.package.export_files(output, 'windows')
        self.assertEqual({name: saved[name] for name in files}, files)
        self.assertEqual(manifest['support_artwork']['files'], sorted(artwork))
        self.assertFalse((reviewed / 'en-US/branding/hero-1920x1080.png').exists())

    def test_readback_runs_before_updating_latest_and_keeps_the_old_snapshot(self):
        files = self.materials('windows')
        first = self.stage('first', 'windows', files)
        old = assets.sync(self.bucket, 'windows', first, push=True, complete=True)['snapshot']
        files['en-US/text/description.txt'] = b'New Store copy'
        second = self.stage('second', 'windows', files)
        data, _, _ = assets.package.export_files(second, 'windows')
        revision = digest(encode(assets.snapshot(data, 'windows')))
        key = assets.object_key('windows', digest(files['en-US/branding/hero-1920x1080.png']))
        get = self.bucket.get

        def damaged_readback(name):
            if name == key and f'windows/manifests/{revision}.json' in self.bucket.data:
                self.assertEqual(assets.latest(self.bucket, 'windows')[0], old)
                return b'bad data', 'etag'
            return get(name)

        with patch.object(self.bucket, 'get', side_effect=damaged_readback):
            with self.assertRaisesRegex(ValueError, 'Missing or corrupt R2 object'):
                assets.sync(self.bucket, 'windows', second, push=True, complete=True, expected_latest=old)
        self.assertEqual(assets.latest(self.bucket, 'windows')[0], old)
        with self.assertRaisesRegex(ValueError, 'reviewed base'):
            assets.sync(self.bucket, 'windows', second, push=True, complete=True, expected_latest='0'*64)
        result = assets.sync(self.bucket, 'windows', second, push=True, complete=True, expected_latest=old)
        self.assertEqual(result['verified_files'], len(data))
        self.assertEqual(assets.latest(self.bucket, 'windows')[0], revision)
        self.assertEqual(assets.resolve(self.bucket, 'windows', old)[0], old)

    def test_pull_all_uses_complete_archives_and_preserves_explicit_historical_restore(self):
        revisions = {}
        for platform in assets.package.PLATFORMS:
            files = self.materials(platform)
            directory = self.stage(platform, platform, files)
            revisions[platform] = assets.sync(self.bucket, platform, directory, push=True, complete=True,
                                              independent=platform != 'windows')['snapshot']

        linux = self.materials('linux')
        del linux['snap-store/featured-banner.png']
        historical = self.stage('older-shape', 'linux', linux)
        self.bucket.clock += timedelta(minutes=1)
        partial = assets.sync(self.bucket, 'linux', historical, push=True, independent=True)['snapshot']
        output = self.root / 'restored'
        result = assets.pull_all(self.bucket, output)
        self.assertEqual({p: row['snapshot'] for p, row in result['verified'].items()}, revisions)
        self.assertTrue((output / 'linux/snap-store/featured-banner.png').is_file())
        for platform in assets.package.PLATFORMS:
            self.assertTrue((output / platform / 'en-US/branding/hero-1920x1080.png').is_file())
            self.assertTrue((output / platform / 'zh-CN/backgrounds/08-check-1920x1080.png').is_file())
        self.assertEqual(assets.pull(self.bucket, 'linux', self.root / 'history', partial)['snapshot'], partial)


class AssetRetention(unittest.TestCase):
    def setUp(self):
        self.bucket = MemoryBucket()
        self.now = datetime.now(timezone.utc).replace(microsecond=0)
        self.cutoff = self.now - timedelta(days=30)
        self.bucket.clock = self.now - timedelta(days=90)
        self.old = self.seed('windows', b'old')
        self.current = self.seed('windows', b'current')
        self.bucket.put('windows/latest.json', encode({'snapshot': self.current}))
        self.old_orphan = assets.object_key('windows', digest(b'old orphan'))
        self.bucket.put(self.old_orphan, b'old orphan')
        self.other = assets.object_key('macos', digest(b'another platform'))
        self.bucket.put(self.other, b'another platform')
        self.bucket.put('windows/objects/unmanaged.txt', b'unknown')
        self.bucket.clock = self.now - timedelta(days=5)
        self.newest = self.seed('windows', b'newest')
        self.young_orphan = assets.object_key('windows', digest(b'young orphan'))
        self.bucket.put(self.young_orphan, b'young orphan')

    def seed(self, platform, label):
        data = self.materials(platform, label)
        index = assets.snapshot(data, platform)
        raw = encode(index)
        for content in data.values():
            key = assets.object_key(platform, digest(content))
            if key not in self.bucket.data:
                self.bucket.put(key, content)
        revision = digest(raw)
        self.bucket.put(f'{platform}/manifests/{revision}.json', raw)
        return revision

    @staticmethod
    def materials(platform, label):
        png = b'\x89PNG\r\n\x1a\n\0\0\0\rIHDR' + bytes(8)
        return export(platform, {'shared.txt': b'shared', 'value.txt': label, 'scene.png': png})

    def plan(self, *retire):
        return assets.retention_plan(self.bucket, 'windows', self.cutoff, retire)

    def apply(self, plan):
        stored = json.loads(json.dumps(plan))
        return retention['apply'](self.bucket, 'windows', stored, now=self.now)

    def upload(self, label, *, independent=False, push=True):
        data = self.materials('windows', label)
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp)
            for name, blob in data.items():
                (source / name).write_bytes(blob)
            return assets.sync(self.bucket, 'windows', source, push=push, independent=independent)

    def test_new_upload_cleans_only_expired_objects_after_the_snapshot_is_committed(self):
        expected = assets.digest(assets.encode(assets.snapshot(self.materials('windows', b'new upload'), 'windows')))
        revived = assets.object_key('windows', digest(b'new upload'))
        self.bucket.put(revived, b'new upload')
        self.bucket.modified[revived] -= timedelta(days=90)
        delete = self.bucket.delete_verified

        def check_commit(key):
            self.assertEqual(assets.latest(self.bucket, 'windows')[0], expected)
            self.assertEqual(assets.lock_state(self.bucket, 'windows')[0]['state'], 'held')
            _, index = assets.resolve(self.bucket, 'windows', expected)
            self.assertEqual(assets.fetch(self.bucket, index, ['value.txt'])['value.txt'], b'new upload')
            delete(key)

        with patch.object(self.bucket, 'delete_verified', side_effect=check_commit):
            result = self.upload(b'new upload')
        self.assertEqual(result['cleanup'], {'deleted_objects': 1, 'deleted_bytes': len(b'old orphan')})
        self.assertEqual(self.bucket.deletes, [self.old_orphan])
        self.assertIn(revived, self.bucket.data)
        self.assertIn(assets.object_key('windows', digest(b'old')), self.bucket.data)
        self.assertIn(self.young_orphan, self.bucket.data)
        self.assertIn(self.other, self.bucket.data)

    def test_independent_upload_cleans_without_advancing_latest_and_noop_does_not_clean(self):
        self.assertNotIn('cleanup', self.upload(b'independent', push=False))
        self.assertIn(self.old_orphan, self.bucket.data)
        new = self.upload(b'independent', independent=True)
        self.assertEqual(assets.latest(self.bucket, 'windows')[0], self.current)
        self.assertEqual(new['cleanup']['deleted_objects'], 1)
        self.bucket.put(self.old_orphan, b'old orphan')
        self.bucket.modified[self.old_orphan] = self.now - timedelta(days=90)
        self.assertNotIn('cleanup', self.upload(b'independent', independent=True))
        self.assertNotIn('cleanup', self.upload(b'current'))
        self.assertIn(self.old_orphan, self.bucket.data)

    def test_failed_commit_preserves_orphans_and_cleanup_error_preserves_committed_snapshot(self):
        put = self.bucket.put

        def fail_manifest(key, value, etag=None):
            if '/manifests/' in key:
                raise OSError('upload interrupted')
            put(key, value, etag)

        with patch.object(self.bucket, 'put', side_effect=fail_manifest), self.assertRaisesRegex(OSError, 'interrupted'):
            self.upload(b'interrupted')
        self.assertIn(self.old_orphan, self.bucket.data)
        self.assertEqual(assets.latest(self.bucket, 'windows')[0], self.current)
        with patch.object(self.bucket, 'delete_verified', side_effect=OSError('deletion interrupted')):
            with self.assertRaisesRegex(ValueError, 'was committed; expired-object cleanup did not finish'):
                self.upload(b'cleanup interrupted')
        revision, index = assets.resolve(self.bucket, 'windows')
        self.assertNotEqual(revision, self.current)
        self.assertEqual(assets.fetch(self.bucket, index, ['value.txt'])['value.txt'], b'cleanup interrupted')
        self.assertIn(self.old_orphan, self.bucket.data)
        self.assertEqual(assets.lock_state(self.bucket, 'windows')[0]['state'], 'idle')

    def test_retire_and_sweep_keep_live_shared_and_recent_objects(self):
        self.bucket.writes.clear()
        plan = self.plan(self.old)
        self.assertEqual(self.bucket.writes, [])
        self.assertEqual([entry['key'] for entry in plan['objects']], [self.old_orphan])
        self.assertEqual(plan['ignored_objects'], 1)
        self.assertEqual(self.apply(plan)['retired_snapshots'], [self.old])
        former = assets.object_key('windows', digest(b'old'))
        self.assertIn(former, self.bucket.data)
        self.assertIn(former, [entry['key'] for entry in self.plan()['objects']])
        self.apply(self.plan())
        for revision in (self.current, self.newest):
            index = assets.resolve(self.bucket, 'windows', revision)[1]
            self.assertEqual(assets.fetch(self.bucket, index, ['shared.txt'])['shared.txt'], b'shared')
        self.assertEqual(assets.latest(self.bucket, 'windows')[0], self.current)
        self.assertNotIn(former, self.bucket.data)
        self.assertIn(self.young_orphan, self.bucket.data)
        self.assertIn(self.other, self.bucket.data)
        self.assertIn('windows/objects/unmanaged.txt', self.bucket.data)

    def test_protected_missing_tampered_or_stale_inventory_refuses(self):
        for protected in (self.current, self.newest):
            with self.assertRaisesRegex(ValueError, 'current or the newest'):
                self.plan(protected)
        approved = self.plan()
        with self.assertRaisesRegex(ValueError, 'different bucket'):
            self.apply(dict(approved, scope='another-account'))
        with self.assertRaisesRegex(ValueError, 'stale'):
            self.apply(dict(approved, objects=[{'key': self.young_orphan}]))
        self.seed('windows', b'concurrent archive references new objects')
        with self.assertRaisesRegex(ValueError, 'stale'):
            self.apply(approved)
        del self.bucket.data[assets.object_key('windows', digest(b'shared'))]
        with self.assertRaisesRegex(ValueError, 'missing or incomplete'):
            self.plan()
        self.assertEqual(self.bucket.deletes, [])

    def test_cleanup_and_upload_serialize_and_recover_after_failure(self):
        approved = self.plan(self.old)
        with assets.write_lock(self.bucket, 'windows') as token:
            with self.assertRaisesRegex(ValueError, 'locked'):
                self.apply(approved)
            with self.assertRaisesRegex(ValueError, 'locked'):
                self.plan()
            with self.assertRaisesRegex(ValueError, 'different owner'):
                assets.release_write_lock(self.bucket, 'windows', token[::-1])
        archive_delete = self.bucket.delete_verified
        def fail_manifest(key):
            if '/manifests/' in key:
                raise OSError('interrupted')
            archive_delete(key)
        with patch.object(self.bucket, 'delete_verified', side_effect=fail_manifest), self.assertRaises(OSError):
            self.apply(approved)
        self.assertNotIn(self.old_orphan, self.bucket.data)
        self.assertTrue(assets.resolve(self.bucket, 'windows', self.old))
        with self.assertRaisesRegex(ValueError, 'stale'):
            self.apply(approved)
        self.assertEqual(self.apply(self.plan(self.old))['retired_snapshots'], [self.old])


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

    def test_store_put_applies_plan_to_fresh_draft_without_response_fields(self):
        expected, _, _, _ = self.plan()
        draft = dict(copy.deepcopy(self.before), id='12', status='PendingCommit', fileUploadUrl='secret')
        draft['packageUploadUrl'] = 'private'
        self.before['applicationPackages'][0]['targetPlatform'] = 'Windows10'
        expected['applicationPackages'][0]['targetPlatform'] = 'Windows10'
        self.before['packageUploadUrl'] = 'private'
        expected['packageUploadUrl'] = 'private'
        body = store.update_payload(draft, self.before, expected)
        self.assertTrue({'id', 'status', 'statusDetails', 'fileUploadUrl', 'packageUploadUrl'}.isdisjoint(body))
        self.assertEqual(body['listings'], expected['listings'])
        self.assertEqual(body['pricing'], store.payload(draft)['pricing'])
        self.assertEqual([p['fileStatus'] for p in body['applicationPackages']], ['PendingDelete', 'PendingUpload'])
        retired, replacement = body['applicationPackages']
        self.assertEqual(retired['id'], '4')
        self.assertNotIn('targetPlatform', retired)
        self.assertEqual(retired['minimumSystemRam'], 'None')
        self.assertEqual(set(replacement), set(store.PACKAGE_UPDATE_FIELDS))
        draft['listings']['en-us']['baseListing']['description'] = 'Concurrent edit'
        with self.assertRaisesRegex(ValueError, 'Draft changed before staging'):
            store.update_payload(draft, self.before, expected)

    def test_store_conflict_stops_without_retry_or_upload(self):
        client = object.__new__(partner.Partner)
        client.app_url = 'https://manage.devcenter.microsoft.com/v1.0/my/applications/TEST'
        client.auth = {}
        conflict = partner.RequestFailed('PUT failed, HTTP 409 (InvalidState)', http_status=409)
        with patch.object(partner, 'request', side_effect=conflict) as request:
            with self.assertRaisesRegex(partner.RequestFailed, 'InvalidState'):
                client.update('12', {})
        request.assert_called_once()

    @patch('store_publish.save')
    @patch('store_partner.upload', side_effect=lambda url, content: digest(content))
    def test_draft_resume_and_no_wait(self, upload, save):
        expected, files, _, _ = self.plan()
        draft = dict(copy.deepcopy(self.before), status='PendingCommit', id='12')
        staged = dict(copy.deepcopy(expected), status='PendingCommit', id='12', fileUploadUrl='hidden')
        client = Mock()
        client.app.side_effect = [('11', '')] + [('11', '12')] * 10
        client.create.return_value = '12'
        client.get.side_effect = [draft, draft, staged, staged, staged]
        client.update.return_value = staged
        client.commit.return_value = {'status': 'CommitStarted', 'statusDetails': {
            'warnings': [{'code': 'PackageValidationWarning'}]}}
        state = {'baseline': '11'}
        self.assertEqual(ci.submit(client, state, self.before, expected, files, 'draft'), 'PendingCommit')
        client.commit.assert_not_called()
        self.assertEqual(ci.submit(client, state, self.before, expected, files, 'resume'), 'CommitStarted')
        client.status.assert_not_called()
        client.commit.assert_called_once()
        self.assertEqual(state['commit_status'], 'CommitStarted')
        client.update.assert_called_once()
        upload.assert_called_once()
        self.assertNotIn('hidden', str(state))

    @patch('store_publish.save')
    @patch('store_publish.time.sleep')
    def test_store_update_waits_for_readback_without_repeating_put(self, sleep, save):
        expected, _, _, _ = self.plan()
        before = dict(copy.deepcopy(self.before), status='PendingCommit', id='12')
        staged = dict(copy.deepcopy(expected), status='PendingCommit', id='12')
        client = Mock()
        client.app.return_value = ('11', '12')
        client.get.side_effect = [before, before, staged, staged]
        client.update.return_value = before
        state = {'baseline': '11', 'sid': '12', 'stage': 'created'}
        self.assertEqual(ci.submit(client, state, self.before, expected, {}, 'draft'), 'PendingCommit')
        client.update.assert_called_once()
        sleep.assert_called_once_with(5)
        client.commit.assert_not_called()

    @patch.dict(os.environ, GITHUB_REPOSITORY=github.REPO, GITHUB_REF='refs/heads/main',
                GITHUB_EVENT_NAME='workflow_dispatch', STORE_MODE='publish')
    def test_publish_closes_only_confirmed_submission(self):
        state = dict(issue='42', tag='v0.22.19', version='1.0.101.0', run='123',
                     locales=337, screenshots_per_locale=8, images=80, sid='12')
        issue = dict(title=github.issue_title(state['tag']), user={'login': 'github-actions[bot]'},
                     state='open', body='')
        with patch.object(github, 'api', return_value=issue), patch.object(github, 'gh') as gh:
            with patch.object(ci, 'publish', return_value=(state, 'PendingCommit')):
                ci.main('publish')
                self.assertNotIn('state=closed', gh.call_args.args)
            gh.reset_mock()
            with patch.object(ci, 'publish', return_value=(dict(state, submitted=True), 'CommitStarted')):
                ci.main('publish')
                gh.assert_called_once()
                self.assertIn('state=closed', gh.call_args.args)
                self.assertIn('state_reason=completed', gh.call_args.args)
                self.assertIn('CommitStarted', ' '.join(gh.call_args.args))

    @patch('store_publish.save')
    def test_replace_store_draft_requires_exact_unstaged_pending_clone(self, save):
        baseline = copy.deepcopy(self.before)
        draft = dict(copy.deepcopy(baseline), id='12', status='PendingCommit')
        client = Mock()
        client.app.side_effect = [('11', '12'), ('11', '12'), ('11', '')]
        client.status.return_value = {'status': 'PendingCommit'}
        client.get.return_value = draft
        state = dict(sid='12', stage='created', baseline='11', listing_only=False, prior_run='88')
        with self.assertRaises(ValueError):
            ci.replace_unstaged_draft(client, state, baseline, '13')
        with self.assertRaises(ValueError):
            ci.replace_unstaged_draft(client, {**state, 'upload': 'a' * 64}, baseline, '12')
        client.delete_draft.assert_not_called()
        ci.replace_unstaged_draft(client, state, baseline, '12')
        client.delete_draft.assert_called_once_with('12')
        self.assertEqual(state['stage'], 'planned')
        self.assertNotIn('sid', state)
        self.assertEqual(state['replacement']['status'], 'PendingCommit')
        self.assertTrue(state['replacement']['deleted'])
        client.create.assert_not_called()

    @patch('store_publish.save')
    def test_replace_store_draft_preserves_a_changed_draft(self, save):
        draft = dict(copy.deepcopy(self.before), id='12', status='PendingCommit')
        draft['pricing']['priceId'] = 'Other'
        client = Mock()
        client.app.return_value = ('11', '12')
        client.status.return_value = {'status': 'PendingCommit'}
        client.get.return_value = draft
        state = dict(sid='12', stage='created', baseline='11', listing_only=False, prior_run='88')
        with self.assertRaisesRegex(ValueError, 'differs from the published baseline'):
            ci.replace_unstaged_draft(client, state, self.before, '12')
        client.delete_draft.assert_not_called()
        save.assert_not_called()

    def test_store_error_reports_codes_without_messages_or_identifiers(self):
        payload = {'error': {'code': 'InvalidState', 'message': 'private@example.invalid',
                             'details': [{'code': 'SubmissionLocked'}, {'code': 'private@example.invalid'}]}}
        payload['error']['details'][0]['message'] = 'minimumSystemRam is required; private@example.invalid'
        self.assertEqual(partner.error_details(BytesIO(encode(payload))),
                         (['InvalidState', 'SubmissionLocked'], ['minimumSystemRam'], ['missing-or-required']))

    @patch.dict(os.environ, XDZIP_STORE_PRODUCT_ID='A' * 12)
    def test_inspect_store_draft_uses_reads_only(self):
        client = Mock(product='A' * 12)
        client.app.return_value = ('11', '12')
        baseline = copy.deepcopy(self.before)
        draft = dict(copy.deepcopy(baseline), id='12', status='PendingCommit')
        client.get.side_effect = [draft, baseline]
        client.status.return_value = {'status': 'PendingCommit'}
        state = {'product': client.product, 'sid': '12', 'baseline': '11', 'stage': 'created', 'tag': 'v0.24.21'}
        with patch.object(partner, 'Partner', return_value=client), patch('builtins.print') as printed:
            ci.inspect_draft(state)
        self.assertTrue(json.loads(printed.call_args.args[0])['matches_published_baseline'])
        self.assertEqual([call[0] for call in client.mock_calls], ['app', 'get', 'get', 'status'])

    def test_lost_create_response_recovers_only_the_logged_pending_id(self):
        line = b'2026-12-30T02:54:44.6096474Z Create response lost. Inspect pending draft 123456\n'
        with patch.object(github, 'run', return_value={'status': 'completed', 'conclusion': 'failure'}), \
                patch.object(github, 'api', return_value={'jobs': [{'name': 'submit', 'id': 99, 'conclusion': 'failure'}]}), \
                patch.object(github, 'gh', return_value=line) as fetch:
            self.assertEqual(github.recover_unconfirmed_draft('88'), '123456')
            fetch.assert_called_once_with('api', f'repos/{github.REPO}/actions/jobs/99/logs')
            fetch.reset_mock()
            self.assertEqual(github.recover_unconfirmed_draft('88', '123456'), '123456')
            fetch.assert_not_called()
            with self.assertRaises(ValueError):
                github.recover_unconfirmed_draft('88', '1/not-a-draft')
            for invalid in (b'', line * 2, line.replace(b'123456', b'(none)')):
                fetch.return_value = invalid
                with self.assertRaises(ValueError):
                    github.recover_unconfirmed_draft('88')

    @patch.dict(os.environ, XDZIP_STORE_PRODUCT_ID='A' * 12)
    def test_resume_lost_create_rejects_a_modified_draft(self):
        state = dict(product='A' * 12, sid='12', baseline='11', tag='v0.24.21', source_run='99',
                     snapshot='keep-existing', stage='planned')
        draft = dict(copy.deepcopy(self.before), id='12', status='PendingCommit')
        draft['pricing']['priceId'] = 'Other'
        client = Mock(product=state['product'])
        client.app.return_value = ('11', '12')
        client.status.return_value = {'status': 'PendingCommit'}
        client.get.side_effect = [draft, self.before]
        with patch.object(partner, 'Partner', return_value=client):
            with self.assertRaisesRegex(ValueError, 'not an untouched clone'):
                ci.publish('resume', '', '', '', state)
        client.update.assert_not_called()
        client.commit.assert_not_called()

    @patch.dict(os.environ, GITHUB_RUN_ID='123', XDZIP_STORE_PRODUCT_ID='A'*12)
    def test_resume_confirmed_commit_without_store_readback(self):
        state = dict(product='A'*12, sid='12', tag='v0.22.19', source_run='99', snapshot='keep-existing',
                     stage='submitted', submitted=True, commit_status='CommitStarted')
        with patch.object(partner, 'Partner', return_value=Mock(product=state['product'])) as factory, \
                patch.object(ci, 'save'):
            resumed, status = ci.publish('resume', '', '', '', state)
            self.assertEqual((resumed['run'], status), ('123', 'CommitStarted'))
            self.assertEqual(factory.return_value.mock_calls, [])

    @patch.dict(os.environ, GITHUB_REPOSITORY=github.REPO, GITHUB_REF='refs/heads/main', STORE_RUN='')
    def test_verify_requires_explicit_receipt_and_does_not_update_issue(self):
        state = dict(submitted=True, product='A'*12, sid='12')
        with patch.object(github, 'prior', return_value=state) as prior, patch.object(github, 'report') as report, \
                patch.object(partner, 'Partner'), patch.object(ci, 'verify', return_value='Published') as verify:
            with self.assertRaisesRegex(ValueError, 'Store publish run ID'):
                ci.main('verify')
            prior.assert_not_called()
            with patch.dict(os.environ, STORE_RUN='123'):
                ci.main('verify')
                prior.assert_called_once_with('123')
                verify.assert_called_once()
                report.assert_not_called()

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
        self.assertIn('needs: [resolve, store-msix, verify-public, recover-inputs]', release)
        self.assertNotIn('PARTNER_CENTER_CLIENT_SECRET', release)


@patch.dict(os.environ, R2_ACCOUNT_ID='a' * 32, R2_BUCKET='example')
class Initialization(unittest.TestCase):
    def setUp(self):
        self.data, self.live, self.before = fixture()
        self.client = Mock(product='A'*12)
        self.client.app.return_value = ('11', '')
        self.client.get.return_value = self.before
        self.before['fileUploadUrl'] = 'not-for-handoff'
        self.bucket = MemoryBucket()
        entries = {store.path(lang, name): entry for lang, items in self.live.items()
                   for name, entry in zip(store.FILES, items)}
        self.images = {path: self.data[path] for path in entries}
        for name, entry in entries.items():
            entry['uri'] = '//store-images.s-microsoft.com/image/' + name
        self.export = bootstrap['export_data']('11', bootstrap['published_copy'](self.before), self.live, self.images)
        self.pin = digest(encode(assets.snapshot(self.export, 'windows')))

    def message(self):
        with patch('store_partner.catalog', return_value=self.live):
            return bootstrap['handoff'](self.client)

    def initialize(self, message, pin):
        def image(item):
            return self.images[item['uri'].split('/image/')[1]]
        with patch.dict(bootstrap['initialize'].__globals__, download=image):
            bootstrap['initialize'](self.bucket, message, pin)

    def test_recover_once_and_check_existing_data(self):
        message = self.message()
        self.assertNotIn(b'not-for-handoff', base64.b64decode(message))
        orphan = assets.object_key('windows', digest(b'expired bootstrap orphan'))
        self.bucket.put(orphan, b'expired bootstrap orphan')
        self.bucket.modified[orphan] -= timedelta(days=90)
        self.initialize(message, self.pin)
        self.assertEqual(self.bucket.asset_writes[-1], 'windows/latest.json')
        self.assertEqual(self.bucket.deletes, [orphan])
        self.bucket.writes.clear()
        self.initialize(message, self.pin)
        self.bucket.data[assets.object_key('windows', digest(self.export['manifest.json']))] = b'broken'
        with self.assertRaisesRegex(ValueError, 'corrupt'):
            self.initialize(message, self.pin)
        self.assertEqual(self.bucket.asset_writes, [])
        for method in (self.client.create, self.client.update, self.client.commit):
            method.assert_not_called()

    def test_preview_checks_digest_without_r2(self):
        with patch.object(self, 'bucket', None), patch('store_assets.R2') as writer:
            self.initialize(self.message(), self.pin)
            with self.assertRaisesRegex(ValueError, 'approved digest'):
                self.initialize(self.message(), 'e' * 64)
            writer.assert_not_called()

    def test_no_write_on_drift(self):
        message = self.message()
        with patch.dict(os.environ, R2_BUCKET='other'), self.assertRaisesRegex(ValueError, 'account or bucket'):
            self.initialize(message, self.pin)
        with self.assertRaisesRegex(ValueError, 'approved digest'):
            self.initialize(message, 'b'*64)
        self.bucket.data['windows/latest.json'] = encode({'snapshot': 'a'*64})
        with self.assertRaisesRegex(ValueError, 'existing snapshot'):
            self.initialize(message, self.pin)
        self.assertEqual(self.bucket.asset_writes, [])
        self.before['listings']['zh-hans-sg']['baseListing']['description'] += ' custom'
        with self.assertRaisesRegex(ValueError, 'Regional copy'):
            self.message()
        self.client.app.return_value = ('11', '12')
        with self.assertRaisesRegex(ValueError, 'active'):
            self.message()

    def test_denies_foreign_hosts_and_reencoded_artwork(self):
        with self.assertRaisesRegex(ValueError, 'address'):
            bootstrap['download'](dict(uri='//store-images.s-microsoft.com.example.org/image/file'))
        item = self.live['zh-CN'][0]
        with patch.dict(bootstrap['download'].__globals__, build_opener=MagicMock()), \
                self.assertRaisesRegex(ValueError, 'Store hash'):
            request = bootstrap['download'].__globals__['build_opener'].return_value.open
            request.return_value.__enter__.return_value.read.return_value = b're-encoded'
            bootstrap['download'](item)
        self.assertTrue(request.call_args.args[0].endswith('?format=png'))

    def test_isolated_environments(self):
        workflow = (assets.ROOT / '.github/workflows/windows-store-initialize.yml').read_text()
        read, writer = workflow.split('\n  initialize:\n')
        self.assertIn('environment: microsoft-store', read)
        self.assertNotIn('R2_SECRET_ACCESS_KEY', read)
        self.assertIn('environment: store-assets-init', writer)
        self.assertIn("github.ref == 'refs/heads/main' && inputs.initialize", writer)
        self.assertNotIn('PARTNER_CENTER_', writer)
        self.assertNotIn('upload-artifact', workflow)


if __name__ == '__main__':
    unittest.main()
