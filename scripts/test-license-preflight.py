"""Exercise the release license entry point without contacting GitHub."""
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch
from urllib.error import HTTPError, URLError

import runtime_attribution as runtime


class PreflightTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.cache = self.root / 'build/review/qt-license-cache'
        self.path = self.cache / 'MIT.txt'
        self.url = 'https://raw.githubusercontent.com/qt/qtbase/' + 'a' * 40 + '/LICENSES/MIT.txt'
        self.data = b'fixture\r\n'
        self.pin = dict(id='MIT', url=self.url, sha256=hashlib.sha256(self.data).hexdigest())
        self.config = self.root / 'scripts/qt-license-sources.json'
        self.config.parent.mkdir()
        self.config.write_text(json.dumps({'licenses': [self.pin]}))
        self.enterContext(patch.object(runtime, 'ROOT', self.root))
        self.enterContext(patch.dict(os.environ, XDZIP_LICENSE_OFFLINE='0'))
        self.fetch = self.enterContext(patch('urllib.request.urlopen'))
        self.sleep = self.enterContext(patch('time.sleep'))

    def invoke(self, *args):
        with patch('sys.argv', ['preflight', *args]):
            runpy.run_path(str(Path(__file__).with_name('preflight-qt-licenses.py')))

    def response(self, data):
        stream = io.BytesIO(data)
        stream.geturl = lambda: self.url
        return stream

    def error(self, code, headers=None):
        return HTTPError(self.url, code, 'sensitive details', headers, None)

    def test_cold_recovery_and_zero_network_hit(self):
        self.fetch.side_effect = [self.error(503), self.response(self.data)]
        self.invoke()
        self.sleep.assert_called_once_with(1)
        self.assertEqual(self.path.read_bytes(), self.data)
        self.fetch.reset_mock()
        self.invoke('--offline')
        runtime.license_materials(self.root / 'out', self.cache)
        self.assertEqual((self.root / 'out/license-texts/MIT.txt').read_bytes(), self.data)
        self.fetch.assert_not_called()

    def test_retry_after_and_connection(self):
        self.fetch.side_effect = [self.error(429, {'Retry-After': '8'}),
                                  URLError(ConnectionResetError()), self.response(self.data)]
        self.invoke()
        self.assertEqual([call.args[0] for call in self.sleep.call_args_list], [8, 2])

    def test_retry_after_date_and_timeout_budget(self):
        with patch('time.time', return_value=0):
            self.assertEqual(runtime.retry_delay('Thu, 01 Jan 1970 00:00:10 GMT', 1), 10)
            self.assertEqual(runtime.retry_delay('malformed', 2), 2)
        self.fetch.side_effect = TimeoutError()
        with patch('runtime_attribution.time.monotonic', side_effect=[0, 0, 90]):
            with self.assertRaisesRegex(ValueError, 'MIT attempt 1/4 TimeoutError'):
                self.invoke()
        self.sleep.assert_not_called()

    def test_permanent_and_over_budget(self):
        for error in [self.error(404), self.error(503, {'Retry-After': '100'})]:
            self.fetch.reset_mock()
            self.fetch.side_effect = error
            with self.assertRaisesRegex(ValueError, f'MIT attempt 1/4 HTTP {error.code}'):
                self.invoke()
            self.assertEqual(self.fetch.call_count, 1)
            self.sleep.assert_not_called()
            self.assertFalse(self.path.exists())

    def test_exhaustion(self):
        self.fetch.side_effect = [self.error(503) for _ in range(4)]
        with self.assertRaisesRegex(ValueError, 'MIT attempt 4/4 HTTP 503'):
            self.invoke()
        self.assertEqual([call.args[0] for call in self.sleep.call_args_list], [1, 2, 4])
        self.assertFalse(self.path.exists())

    def test_corrupt_bytes_cache_and_missing(self):
        self.fetch.return_value = self.response(b'wrong')
        with self.assertRaisesRegex(ValueError, 'hash mismatch for MIT'):
            self.invoke()
        self.assertEqual(list(self.cache.iterdir()), [])
        self.fetch.reset_mock()
        with self.assertRaisesRegex(ValueError, 'Missing Qt license MIT'):
            self.invoke('--offline')
        self.path.write_bytes(b'wrong')
        with self.assertRaisesRegex(ValueError, 'hash mismatch for MIT'):
            self.invoke()
        self.fetch.assert_not_called()

    def test_unpinned_url_and_interrupted_replace(self):
        self.fetch.return_value = self.response(self.data)
        with patch.object(Path, 'replace', side_effect=OSError), self.assertRaises(OSError):
            self.invoke()
        self.assertEqual(list(self.cache.iterdir()), [])
        self.pin['url'] = self.url.replace('a' * 40, 'main')
        self.config.write_text(json.dumps({'licenses': [self.pin]}))
        with self.assertRaisesRegex(ValueError, 'Unpinned'):
            self.invoke()
        self.assertEqual(self.fetch.call_count, 1)


if __name__ == '__main__':
    unittest.main()
