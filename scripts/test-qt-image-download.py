#!/usr/bin/env python3
"""Exercise pinned image source downloads and transient failures."""
import hashlib
import io
from pathlib import Path
import tarfile
import tempfile
import unittest
import urllib.error
from unittest.mock import patch

import qt_image_security as image


class ImageDownloadTests(unittest.TestCase):
    def fixture(self, root):
        archive = root/'sample.tar.xz'
        with tarfile.open(archive, 'w:xz') as output:
            data = b'owned test data'
            entry = tarfile.TarInfo('sample/content')
            entry.size = len(data)
            output.addfile(entry, io.BytesIO(data))
        content = archive.read_bytes()
        archive.unlink()
        item = {'file': archive.name, 'url': 'https://invalid.test/sample',
                'sha256': hashlib.sha256(content).hexdigest()}
        return item, content

    def test_transient_http_and_interrupted_body_retry_from_start(self):
        class Interrupted(io.BytesIO):
            def read(self, size=-1):
                data = super().read(12)
                if data:
                    return data
                raise TimeoutError('interrupted')

        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            item, content = self.fixture(root)
            failure = urllib.error.HTTPError(item['url'], 502, 'unavailable', None, None)
            with patch.object(image.urllib.request, 'urlopen', side_effect=[
                    Interrupted(content[:12]), failure, io.BytesIO(content)]) as download, \
                    patch.object(image.time, 'sleep') as sleep:
                result = image.unpack(item, root/'cache', root/'work')
            self.assertEqual((result/'content').read_bytes(), b'owned test data')
            self.assertEqual((root/'cache'/item['file']).read_bytes(), content)
            self.assertEqual(download.call_count, 3)
            self.assertEqual([call.args[0] for call in sleep.call_args_list], [2, 4])
            self.assertEqual(list((root/'cache').glob('*.download')), [])

    def test_permanent_http_and_checksum_failure_do_not_retry(self):
        for response, expected in ((urllib.error.HTTPError('https://invalid.test', 404, 'missing', None, None),
                                    urllib.error.HTTPError), (io.BytesIO(b'wrong'), ValueError)):
            self.addCleanup(response.close)
            with self.subTest(expected=expected), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                item, _ = self.fixture(root)
                with patch.object(image.urllib.request, 'urlopen', side_effect=[response] if isinstance(response, Exception)
                                  else None, return_value=response) as download, \
                        patch.object(image.time, 'sleep') as sleep:
                    with self.assertRaises(expected):
                        image.unpack(item, root/'cache', root/'work')
                self.assertEqual(download.call_count, 1)
                sleep.assert_not_called()
                self.assertEqual(list((root/'cache').iterdir()), [])

    def test_exhaustion_leaves_no_partial_archive(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            item, _ = self.fixture(root)
            with patch.object(image.urllib.request, 'urlopen', side_effect=TimeoutError('timeout')) as download, \
                    patch.object(image.time, 'sleep'):
                with self.assertRaises(TimeoutError):
                    image.unpack(item, root/'cache', root/'work')
            self.assertEqual(download.call_count, 3)
            self.assertEqual(list((root/'cache').iterdir()), [])


if __name__ == '__main__':
    unittest.main()
