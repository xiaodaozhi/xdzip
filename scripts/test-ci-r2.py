"""Offline tests for the optional mirror. Install ci-r2-requirements.txt first."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import redirect_stdout
from dataclasses import replace
import hashlib
import io
import json
import os
from pathlib import Path
import tempfile
import threading
import unittest
from unittest.mock import patch

from botocore.exceptions import ClientError
import ci_r2 as cache
import qt_network_bundle as network
import qt_image_bundle as image
import sparkle_reuse as sparkle


def http(code):
    return ClientError({'Error': {'Code': str(code), 'Message': 'private'},
                        'ResponseMetadata': {'HTTPStatusCode': code}}, 'GetObject')


class FakeR2:
    def __init__(self):
        self.store = {}
        self.lock = threading.Lock()
        self.writes = 0
        self.calls = 0
        self.errors = []

    def put_object(self, *, Bucket, Key, IfNoneMatch, Body):
        assert Bucket == cache.BUCKET and IfNoneMatch == '*'
        with self.lock:
            if Key in self.store:
                raise http(412)
            self.store[Key] = Body.read()
            self.writes += 1

    def get_object(self, *, Bucket, Key):
        assert Bucket == cache.BUCKET
        self.calls += 1
        if self.errors:
            raise self.errors.pop(0)
        if Key not in self.store:
            raise http(404)
        data = self.store[Key]
        return dict(ContentLength=len(data), Body=io.BytesIO(data))


class R2Tests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.fake = FakeR2()
        self.reader = cache.Mirror(self.fake, False, 60)
        self.writer = cache.Mirror(self.fake, True, 60)
        self.data = b'owned archive bytes'
        self.pin = cache.Pin('qt-source', '6.8.2', 'https://download.qt.io/archive/qt/fixture',
                             hashlib.sha256(self.data).hexdigest(), self.root / 'qtbase.tar.xz', 1024)
        self.pin.path.write_bytes(self.data)
        self.dest = replace(self.pin, path=self.root / 'consumer/qtbase.tar.xz')
        self.sleep = self.enterContext(patch.object(cache.time, 'sleep'))

    def test_auto_fill_checks_staged_inputs_and_skips_verified_hits(self):
        incoming = self.root/'incoming'
        stage = incoming/'dependency-fill-linux'
        cache.stage_inputs([self.pin], stage, read_hits={self.pin.sha256})
        self.assertFalse(stage.exists())
        cache.stage_inputs([self.pin], stage)
        with patch.object(cache, 'INCOMING', incoming), patch.object(cache, 'pins', return_value=[self.pin]):
            cache.process_scope(self.writer, 'native', 'fill')
            self.assertEqual(cache.process(self.reader, self.dest)[0], 'hit')
            (stage/self.pin.sha256).write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'mismatch'):
                cache.process_scope(self.writer, 'native', 'fill')
        self.assertEqual(self.fake.writes, 2)

    def test_auto_fill_retries_service_outage_but_rejects_changed_bytes(self):
        self.fake.errors = [http(503)] * 3
        self.assertEqual(cache.process(self.writer, self.pin, optional=True), ('unavailable', 0))
        self.assertEqual(self.fake.writes, 0)
        self.assertEqual(cache.process(self.writer, self.pin, optional=True)[0], 'seeded')
        self.assertEqual(cache.process(self.reader, self.dest)[0], 'hit')
        self.pin.path.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'mismatch'):
            cache.process(self.writer, self.pin, optional=True)

    def test_auto_fill_requires_approved_dispatch(self):
        with patch.dict(os.environ, {}, clear=True):
            with self.assertRaisesRegex(ValueError, 'trusted main release'):
                cache.connect('fill')
            with patch.dict(os.environ, GITHUB_ACTIONS='true', GITHUB_EVENT_NAME='workflow_dispatch',
                            GITHUB_WORKFLOW_REF='xiaodaozhi/xdzip/.github/workflows/release.yml@refs/heads/main'):
                self.assertIsNone(cache.connect('fill'))

    def test_store_namespace_is_unreachable(self):
        for key in ('windows/latest.json', 'windows/snapshots/example.json',
                    'ci-cache/manifests/../../windows/latest.json'):
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, 'object key'):
                self.writer.transfer(key, body=io.BytesIO(self.data))
            with self.assertRaisesRegex(ValueError, 'object key'):
                self.reader.transfer(key)
        self.assertEqual((self.fake.calls, self.fake.writes), (0, 0))

    def test_same_mac_raw_input_and_concurrent_seed(self):
        with ThreadPoolExecutor(2) as pool:
            rows = list(pool.map(lambda p: cache.process(self.writer, p), [self.pin, self.pin]))
        self.assertEqual(sorted(status for status, _ in rows), ['existing', 'seeded'])
        self.assertEqual(self.fake.writes, 2)
        for arch in ('arm64', 'x86_64'):
            dest = replace(self.pin, path=self.root / arch / 'qtbase.tar.xz')
            self.assertEqual(cache.process(self.reader, dest), ('hit', len(self.data)))
            self.assertEqual(dest.path.read_bytes(), self.data)
            self.assertEqual(cache.process(self.reader, dest)[0], 'local')
        self.assertEqual(self.fake.writes, 2)
        with self.assertRaises(PermissionError):
            self.reader.publish(self.pin)
        self.assertNotEqual(self.pin.manifest, replace(self.pin, version='6.8.3').manifest)

    def test_miss_timeout_transient_and_deadline(self):
        self.assertEqual(cache.process(self.reader, self.dest), ('miss', 0))
        self.assertEqual(self.fake.calls, 1)
        self.fake.errors = [TimeoutError(), http(503), http(429)]
        self.assertEqual(cache.process(self.reader, self.dest), ('unavailable', 0))
        self.assertEqual([c.args[0] for c in self.sleep.call_args_list], [1, 2])
        self.assertFalse(self.dest.path.exists())
        cache.process(self.writer, self.pin)
        self.fake.errors = [http(503)]
        self.assertEqual(cache.process(self.reader, self.dest)[0], 'hit')
        self.reader.deadline = 0
        self.assertEqual(cache.process(self.reader, replace(self.dest, path=self.root/'second'))[0], 'unavailable')

    def test_invalid_bytes_cannot_seed_or_restore(self):
        with self.assertRaises(ValueError):
            cache.process(self.writer, replace(self.pin, sha256='0'*64))
        self.fake.store[self.pin.blob] = b'X' * len(self.data)
        with self.assertRaises(ValueError):
            cache.process(self.writer, self.pin)
        self.assertNotIn(self.pin.manifest, self.fake.store)
        self.fake.store.clear()
        cache.process(self.writer, self.pin)
        for data in [b'x', b'x' * len(self.data), self.data + b'x', None]:
            if data is None:
                del self.fake.store[self.pin.blob]
            else:
                self.fake.store[self.pin.blob] = data
            with self.assertRaises(ValueError):
                cache.process(self.reader, self.dest)
            self.assertEqual(list(self.dest.path.parent.iterdir()), [])

    def test_manifest_confusion_and_bad_local_file(self):
        cache.process(self.writer, self.pin)
        for fields in [dict(bytes=-1), dict(bytes=2048), dict(url='file:///etc/passwd'),
                       dict(sha256='f'*64), dict(kind='binary'), dict(path='../../bad')]:
            spoof = {**self.pin.identity, 'bytes': len(self.data), **fields}
            self.fake.store[self.pin.manifest] = cache.encode(spoof)
            with self.assertRaises(ValueError):
                cache.process(self.reader, self.dest)
        self.pin.path.write_bytes(b'bad')
        with self.assertRaises(ValueError):
            cache.process(self.reader, self.pin)

    def test_reject_unreviewed_uri_and_link(self):
        scripts = self.root / 'scripts'
        scripts.mkdir()
        for name, url in [('MIT', 'https://raw.githubusercontent.com.evil.test/qt/qtbase/LICENSE'),
                          ('../tmp', 'https://raw.githubusercontent.com/qt/qtbase/' + 'a'*40 + '/MIT.txt')]:
            (scripts / 'qt-license-sources.json').write_text(json.dumps(dict(
                qt_version='6.8.2', licenses=[dict(id=name, url=url, sha256='a'*64)])))
            with self.assertRaises(ValueError):
                list(cache.pins('licenses', self.root))
        link = self.root/'linked'
        link.symlink_to(self.root, target_is_directory=True)
        with self.assertRaises(ValueError):
            cache.process(self.reader, replace(self.pin, path=link/'secret'))
        with patch.dict(os.environ, XDZIP_CI_R2_READ_KEY='fixture', XDZIP_CI_R2_READ_SECRET='fixture',
                        XDZIP_CI_R2_ACCOUNT='wrong.test/redirect'):
            with self.assertRaises(ValueError):
                cache.connect('read')

    def test_real_manifests_and_cli_without_credentials(self):
        self.assertEqual({p.kind for p in cache.pins('native')}, {'qt-source', 'crate'})
        self.assertTrue(list(cache.pins('licenses')))
        with patch.dict(os.environ, {}, clear=True):
            for args, status in [([], 'disabled'), (['--mode', 'read'], 'unconfigured')]:
                with redirect_stdout(io.StringIO()) as out:
                    cache.main(['--scope', 'native', *args])
                self.assertEqual(json.loads(out.getvalue())['status'], status)
            with self.assertRaises(ValueError):
                cache.connect('seed') or cache.main(['--mode', 'seed', '--scope', 'licenses'])
        with patch.dict(os.environ, GITHUB_ACTIONS='true'), self.assertRaises(ValueError):
            cache.connect('seed')

    def test_cli_read_metrics_and_no_write(self):
        cache.process(self.writer, self.pin)
        with patch.object(cache, 'connect', return_value=self.reader), patch.object(
                cache, 'pins', return_value=[self.dest]), redirect_stdout(io.StringIO()) as out:
            cache.main(['--mode', 'read', '--scope', 'native'])
        report = json.loads(out.getvalue())
        self.assertEqual(report['hit_ratio'], 1)
        self.assertEqual(report['bytes_by_result'], {'hit': len(self.data)})
        self.assertEqual(self.fake.writes, 2)

    def test_real_sdk_serializes_conditional_write_and_read(self):
        from botocore.awsrequest import AWSResponse
        from botocore.httpsession import URLLib3Session
        objects = {}

        class Bytes(io.BytesIO):
            def stream(self, **kwargs):
                yield self.read()

        def dispatch(_, request):
            self.assertTrue(request.url.startswith('https://' + 'a'*32 +
                            '.r2.cloudflarestorage.com/xdzip-assets/ci-cache/'))
            self.assertIn('Authorization', request.headers)
            if request.method == 'PUT':
                self.assertEqual(request.headers['If-None-Match'], b'*')
                objects[request.url] = request.body.read()
                return AWSResponse(request.url, 200, {}, Bytes(b''))
            self.assertEqual(request.method, 'GET')
            if request.url not in objects:
                return AWSResponse(request.url, 404, {}, Bytes(b"<Error><Code>NoSuchKey</Code></Error>"))
            payload = objects[request.url]
            return AWSResponse(request.url, 200, {'content-length': str(len(payload))}, Bytes(payload))

        env = dict(XDZIP_CI_R2_ACCOUNT='a'*32, XDZIP_CI_R2_READ_KEY='fake-read',
                   XDZIP_CI_R2_READ_SECRET='fake', XDZIP_CI_R2_SEED_KEY='fake-seed',
                   XDZIP_CI_R2_SEED_SECRET='fake', AWS_EC2_METADATA_DISABLED='true')
        with patch.dict(os.environ, env, clear=True), patch.object(URLLib3Session, 'send', dispatch):
            cache.process(cache.connect('seed'), self.pin)
            self.assertEqual(cache.process(cache.connect('read'), self.dest), ('hit', len(self.data)))
            self.assertEqual(self.data, self.dest.path.read_bytes())

    def test_compiled_keys_are_separate(self):
        inputs = dict(os='darwin', arch='arm64', toolchain=['clang', 'sdk'],
                      recipe_sha256='a'*64, core_sha256='b'*64)
        for key in (network.key, image.key, sparkle.key):
            for field in inputs:
                self.assertNotEqual(key(inputs), key({**inputs, field: 'changed'}))


if __name__ == '__main__':
    unittest.main()
