"""Reviewed Qt desktop raw archives. Never discover pins on release runners."""
import hashlib
from html.parser import HTMLParser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import re
import shutil
import tempfile
from threading import Thread
import urllib.request
import xml.etree.ElementTree as ET

from ci_r2 import Pin, ROOT, validate

HOSTS = {'windows': ('windows_x86', 'win64_msvc2022_64', 224872160),
         'linux': ('linux_x64', 'linux_gcc_64', 204360127),
         'mac': ('mac_x64', 'clang_64', 781990443)}
VERSION = '6.8.2'
ORIGIN = 'https://download.qt.io'
LOCK = ROOT / 'scripts/qt-sdk-archives.json'


def repository(host):
    return f'/online/qtsdkrepository/{HOSTS[host][0]}/desktop/qt6_682/qt6_682/'


def packages(host):
    return ['qt.qt6.682.' + module + HOSTS[host][1] for module in ('', 'addons.qtimageformats.')]


def resolve(host, records, root=ROOT):
    """Build the exact two aqt package records and their local content allowlist."""
    xml = ET.Element('Updates')
    pins = {}
    if set(records) != set(packages(host)):
        raise ValueError('Expected base and qtimageformats')
    for name in packages(host):
        group = records[name]
        version = group['version']
        if not re.fullmatch(r'6\.8\.2-0-\d{12}', version):
            raise ValueError('Unexpected Qt version')
        archives = []
        for item in group['archives']:
            prefix = ORIGIN + repository(host) + name + '/' + version
            archive = item['url'].removeprefix(prefix)
            if (not re.fullmatch(r'[a-zA-Z0-9_.+-]+\.7z', archive) or '..' in archive or archive in archives
                    or item['url'] != prefix + archive or type(item['bytes']) is not int):
                raise ValueError('Unexpected Qt archive')
            archives.append(archive)
            path = root / 'build/qt-sdk-cache' / host / archive
            if path in pins:
                raise ValueError('Conflicting Qt destinations')
            pins[path] = Pin('qt-sdk', VERSION, item['url'], item['sha256'], path, item['bytes'])
        if not archives:
            raise ValueError('Missing Qt archives')
        package = ET.SubElement(xml, 'PackageUpdate')
        for key, value in [('Name', name), ('Version', version), ('DownloadableArchives', ', '.join(archives))]:
            ET.SubElement(package, key).text = value
    if sum(p.limit for p in pins.values()) != HOSTS[host][2]:
        raise ValueError('Unexpected Qt SDK total size')
    return ET.tostring(xml), list(pins.values())


class Text(HTMLParser):
    def __init__(self):
        super().__init__()
        self.parts = []

    def handle_data(self, data):
        self.parts.append(data)


def metadata(url):
    # Never take checksums or package names from third-party mirrors.
    class NoRedirect(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, *args):
            return None

    with urllib.request.build_opener(NoRedirect).open(url, timeout=20) as response:
        return response.read().decode('utf-8')


def review(host):
    """Operator-only metadata refresh. Output goes to stdout for separate review."""
    folder = ORIGIN + repository(host)
    updates = ET.fromstring(metadata(folder + 'Updates.xml'))
    result = {}
    for name in packages(host):
        package, = [p for p in updates.findall('PackageUpdate') if p.findtext('Name') == name]
        version = package.findtext('Version')
        if package.findall('.//Operation[@name="Extract"]'):
            raise ValueError('Review custom extract paths')
        archives = []
        for filename in package.findtext('DownloadableArchives').split(','):
            path = name + '/' + version + filename.strip()
            if not re.fullmatch(r'[a-zA-Z0-9_.+-]+/[a-zA-Z0-9_.+-]+\.7z', path) or '..' in path:
                raise ValueError('Unsafe Qt path')
            url = folder + path
            parser = Text()
            parser.feed(metadata(url + '.mirrorlist'))
            page = ' '.join(''.join(parser.parts).split())
            if 'Path: ' + repository(host) + path + ' ' not in page:
                raise ValueError('Wrong MirrorBrain path')
            digest, = re.findall(r'SHA-256 Hash:\s*([0-9a-f]{64})\b', page)
            size, = re.findall(r'\((\d+) bytes\)', page)
            archives.append(dict(url=url, bytes=int(size), sha256=digest))
        result[name] = dict(version=version, archives=archives)
    resolve(host, result)
    return result


def locked(host):
    return resolve(host, json.loads(LOCK.read_bytes())['hosts'][host])


def install(run, python, args, downloads):
    """Run stock aqt with per-invocation metadata, trust and fallback endpoints."""
    host, target, version, arch = args[:4]
    if (target, version, arch) != ('desktop', VERSION, HOSTS[host][1]):
        raise ValueError('Wrong Qt SDK target')
    xml, pins = locked(host)
    index = repository(host) + 'Updates.xml'
    files = {index: xml, index + '.sha256': hashlib.sha256(xml).hexdigest().encode()}
    requested = set()
    expected = {index, index + '.sha256'}
    for pin in pins:
        if '--noarchives' in args and '.addons.qtimageformats.' not in pin.url:
            continue
        if any(p.is_symlink() or (hasattr(p, 'is_junction') and p.is_junction())
               for p in (pin.path, *pin.path.parents)):
            raise ValueError('Linked Qt SDK input')
        with pin.path.open('rb') as stream:
            validate(pin, stream, pin.limit)
        key = pin.url.removeprefix(ORIGIN)
        expected.update((key, key + '.sha256'))
        files[key] = pin.path
        files[key + '.sha256'] = pin.sha256.encode()

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            item = files.get(self.path)
            if item is None:
                self.send_error(404)
                return
            requested.add(self.path)
            self.send_response(200)
            self.send_header('Content-Length', str(len(item) if isinstance(item, bytes) else item.stat().st_size))
            self.end_headers()
            if isinstance(item, bytes):
                self.wfile.write(item)
            else:
                with item.open('rb') as stream:
                    shutil.copyfileobj(stream, self.wfile)

    with ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server, tempfile.TemporaryDirectory() as folder:
        base = f'http://127.0.0.1:{server.server_port}'
        config = Path(folder) / 'aqt.ini'
        config.write_text(f'[aqt]\nbaseurl = {base}\n[requests]\nhash_algorithm = sha256\n'
                          'INSECURE_NOT_FOR_PRODUCTION_ignore_hash = False\nmax_retries_to_retrieve_hash = 1\n'
                          f'[mirrors]\ntrusted_mirrors = {base}\nfallbacks = {base}\n', encoding='ascii')
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            run([python, '-m', 'aqt', '--config', str(config), 'install-qt', *args, '--base', base],
                cwd=downloads)
        finally:
            server.shutdown()
            thread.join()
        if requested != expected:
            raise ValueError('Incomplete Qt SDK installation')


if __name__ == '__main__':
    import datetime
    print(json.dumps(dict(source='Updates.xml + each official URL.mirrorlist',
                          reviewed=datetime.date.today().isoformat(),
                          hosts={host: review(host) for host in HOSTS}), indent=2))
