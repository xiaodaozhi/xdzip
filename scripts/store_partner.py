"""MSIX submission API. Never log request bodies, SAS URLs or access tokens."""
import base64
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from http.client import HTTPException
import re
import time
from urllib.error import HTTPError
from urllib.parse import urlencode, urlsplit
from urllib.request import Request, build_opener

from store_assets import digest, encode, require
from store_listing import SOURCES, UPDATE_FIELDS, PACKAGE_UPDATE_FIELDS, catalog_images, listing

HOST = 'https://manage.devcenter.microsoft.com'


class RequestFailed(RuntimeError):
    def __init__(self, message='', *, http_status=0):
        super().__init__(message)
        self.http_status = http_status


def error_details(response):
    """Return fixed diagnostic terms only. Never print the provider's message."""
    try:
        data = json.loads(response.read(65536))
    except (OSError, ValueError, HTTPException):
        return [], [], []
    if not isinstance(data, dict):
        return [], [], []
    error = data.get('error')
    headers = [data, error] if isinstance(error, dict) else [data]
    codes, fields, reasons = set(), set(), set()
    field_names = (*UPDATE_FIELDS, *PACKAGE_UPDATE_FIELDS, 'baseListing', 'releaseNotes', 'images',
                   'priceId', 'languages', 'targetPlatform', 'fileUploadUrl', 'packageUploadUrl')
    categories = {
        'missing-or-required': r'required|missing|must be provided',
        'length-limit': r'too long|maximum.{0,20}length|character limit',
        'not-supported': r'not supported|unsupported',
        'duplicate': r'duplicate|already exists',
        'conflicting-state': r'locked|not editable|current state|in progress',
    }
    for item in headers:
        details = item.get('details')
        for entry in [item, *details] if isinstance(details, list) else [item]:
            if not isinstance(entry, dict):
                continue
            code = entry.get('code', '')
            if isinstance(code, str) and re.fullmatch(r'[A-Za-z][A-Za-z0-9_.-]{0,89}', code):
                codes.add(code)
            message = ' '.join(str(entry.get(key, '')) for key in ('message', 'target', 'parameterName'))
            fields.update(name for name in field_names if re.search(r'\b' + name + r'\b', message, re.I))
            reasons.update(name for name, pattern in categories.items() if re.search(pattern, message, re.I))
    return sorted(codes), sorted(fields), sorted(reasons)


def request(url, method='GET', headers=None, body=None, blob=False):
    opener = build_opener(listing['NoRedirect']())
    for attempt in range(3):
        try:
            req = Request(url, method=method, headers=headers or {}, data=body)
            with opener.open(req, timeout=360 if blob else 180) as response:
                if blob:
                    return response.status, response.headers
                return json.load(response)
        except (OSError, ValueError, HTTPException) as exc:
            code = exc.code if isinstance(exc, HTTPError) else 0
            if method != 'GET' or attempt == 2 or (code and code != 429 and code < 500):
                codes, fields, reasons = error_details(exc) if isinstance(exc, HTTPError) else ([], [], [])
                suffix = ' (' + ', '.join(codes) + ')' if codes else ''
                if fields:
                    suffix += ' fields=' + ','.join(fields)
                if reasons:
                    suffix += ' reasons=' + ','.join(reasons)
                if isinstance(exc, HTTPError) and urlsplit(url).hostname == urlsplit(HOST).hostname:
                    request_id = exc.headers.get('MS-CorrelationId') or exc.headers.get('x-ms-request-id', '')
                    if re.fullmatch(r'[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}', request_id, re.I):
                        suffix += ' correlation=' + request_id
                raise RequestFailed(f'{method} failed, HTTP {code or "response unavailable"}{suffix}',
                                    http_status=code) from None
            delay = getattr(exc, 'headers', {}).get('Retry-After', '')
            time.sleep(min(int(delay), 60) if delay.isdigit() else 2 ** attempt)


def catalog(product_id, *, include_uri=False):
    def fetch(lang):
        query = urlencode({'bigIds': product_id, 'market': lang.split('-')[1],
                           'languages': lang, 'fieldsTemplate': 'Details'})
        products = request('https://displaycatalog.mp.microsoft.com/v7.0/products?' + query)['Products']
        require(len(products) == 1 and products[0]['ProductId'].upper() == product_id, 'Wrong public Store product')
        return lang, catalog_images(products[0], lang, include_uri=include_uri)
    with ThreadPoolExecutor(max_workers=5) as pool:
        return dict(pool.map(fetch, SOURCES))


def upload(url, content):
    target = urlsplit(url)
    require(target.scheme == 'https' and re.fullmatch(r'[a-z0-9]+\.blob\.core\.windows\.net', target.netloc)
            and target.query and not target.fragment, 'Not an Azure ingestion blob')
    # Content-MD5 is Azure's transfer receipt. Pin the archive separately with SHA-256.
    md5 = base64.b64encode(hashlib.md5(content, usedforsecurity=False).digest()).decode('ascii')
    headers = {'x-ms-blob-type': 'BlockBlob', 'Content-MD5': md5, 'Content-Type': 'application/zip'}
    try:
        status, receipt = request(url, 'PUT', headers, content, blob=True)
        require(status == 201 and receipt.get('Content-MD5') == md5, 'Upload integrity check failed')
    except RequestFailed:
        # A lost PUT response may already have committed the blob. Never blindly retry.
        status, receipt = request(url, 'HEAD', blob=True)
        require(status == 200 and receipt.get('Content-MD5') == md5 and
                int(receipt.get('Content-Length', '-1')) == len(content), 'Unconfirmed blob upload')
    return digest(content)


class Partner:
    def __init__(self, product):
        require(re.fullmatch('[0-9A-Z]{12}', product), 'Missing or invalid Store product ID')
        self.product = product
        self.app_url = HOST + '/v1.0/my/applications/' + product
        self.auth = {'Authorization': 'Bearer ' + listing['access_token'](), 'Content-Type': 'application/json'}

    def app(self):
        result = request(self.app_url, headers=self.auth)
        require(result['id'] == self.product and result['primaryName'].casefold() == 'xdzip', 'Wrong Store account/product')
        return str(result['lastPublishedApplicationSubmission']['id']), str(
            (result.get('pendingApplicationSubmission') or {}).get('id') or '')

    def submission(self, sid, suffix=''):
        require(re.fullmatch('[0-9]+', sid), 'Invalid Store submission ID')
        return self.app_url + '/submissions/' + sid + suffix

    def get(self, sid):
        data = request(self.submission(sid), headers=self.auth)
        require(data['id'] == sid, 'Unexpected Store submission')
        return data

    def status(self, sid):
        return request(self.submission(sid, '/status'), headers=self.auth)

    def create(self):
        try:
            return request(self.app_url + '/submissions', 'POST', self.auth)['id']
        except RequestFailed:
            _, pending = self.app()
            raise RequestFailed('Create response lost. Inspect pending draft ' + (pending or '(none)')) from None

    def delete_draft(self, sid):
        status, _ = request(self.submission(sid), 'DELETE', self.auth, blob=True)
        require(status in (200, 204), 'Partner Center did not confirm draft deletion')

    def update(self, sid, body):
        try:
            request(self.submission(sid), 'PUT', self.auth, encode(body))
        except RequestFailed as error:
            if error.http_status in (400, 409):
                raise
            # The caller validates the readback before uploading or committing.
            print(f'Partner Center draft update response: {error}', flush=True)
        return self.get(sid)

    def commit(self, sid):
        try:
            return request(self.submission(sid, '/commit'), 'POST', self.auth, b'{}')
        except RequestFailed:
            return self.status(sid)
