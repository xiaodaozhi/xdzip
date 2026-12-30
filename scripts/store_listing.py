"""Build and compare a complete Partner Center update without network calls."""
import base64
import copy
import csv
import io
import json
import re
import runpy
import struct
import xml.etree.ElementTree as ET
from zipfile import ZipFile, ZipInfo

from store_assets import ROOT, digest, require

listing = runpy.run_path(str(ROOT / 'scripts/prepare-windows-store-listings.py'))
SOURCES = listing['read_json'](listing['LOCALES'])['sources']
LANGUAGES = {x['id'] for x in listing['read_json'](ROOT / 'resources/ui-languages.json')['languages']}
MAPPING = listing['locale_map'](SOURCES, LANGUAGES, [x.lower() for x in LANGUAGES])
FILES = listing['SCREENSHOT_FILES']
SCENES = listing['SCENES']  # Legacy four-scene exports remain readable.
PUBLICATION_SCENES = tuple(listing['read_json'](listing['MARKETING'])['publication_scenes'])
PUBLICATION_FILES = tuple(f'{scene}-1920x1080.png' for scene in PUBLICATION_SCENES)
require(PUBLICATION_SCENES[:len(SCENES)] == SCENES and len(PUBLICATION_SCENES) == 8, 'Invalid publication scene specification')
COPY = {'description': 'description', 'shortDescription': 'short-description',
        'copyrightAndTrademarkInfo': 'copyright', 'features': 'features', 'keywords': 'keywords'}
PROPERTIES = {'Title': 'title', 'Description': 'description', 'ReleaseNotes': 'releaseNotes',
              'ShortTitle': 'shortTitle', 'ShortDescription': 'shortDescription',
              'DevStudio': 'devStudio', 'CopyrightTrademarkInformation': 'copyrightAndTrademarkInfo'}
PACKAGE = 'xdzip-windows-x64.msix'


def package_info(files, revision, version, identity, run_id=None):
    def receipt(name):
        return json.loads(files[name])

    package = files[PACKAGE]
    sha = digest(package)
    meta = receipt('windows-msix.json')
    if run_id:
        handoff = receipt('receipt.json')
        require(all(handoff.get(k) == v for k, v in dict(repository='xiaodaozhi/xdzip', revision=revision,
                run_id=str(run_id), platform='windows', architecture='X64').items()), 'Windows handoff mismatch')
    checks = ('store-msix-verify.json', 'package-runtime.json') if run_id else ('verify.json', 'verify-runtime.json')
    for name in ('package-msix.json', *checks):
        report = receipt(name)
        require(report['status'] == 'passed' and report['platform'] == 'windows' and
                report['source']['revision'] == revision and report['source']['dirty'] is False,
                'Invalid package evidence ' + name)
        if 'runtime' not in name:
            require(any(a['file'] == PACKAGE and a['sha256'] == sha and a['bytes'] == len(package)
                        for a in report['artifacts']), 'Package size or hash mismatch')
    with ZipFile(io.BytesIO(package)) as archive:
        require('AppxSignature.p7x' not in archive.namelist() and archive.namelist().count('AppxManifest.xml') == 1
                and archive.testzip() is None, 'Expected an intact unsigned MSIX')
        manifest = ET.fromstring(archive.read('AppxManifest.xml'))
    actual = manifest.find('{*}Identity').attrib
    require(meta['version'] == version == actual['Version'] and meta['channel'] == 'store'
            and meta['status'] == 'passed' and meta['signed'] is False and meta['sha256'] == sha
            and meta['modern_context_menu_declaration'] is True and actual['ProcessorArchitecture'] == 'x64'
            and actual['Publisher'] == meta['publisher'] and actual['Name'] == meta['name']
            and all(identity[k] and meta[k] == identity[k] for k in ('name', 'publisher', 'publisher_display_name'))
            and manifest.findtext('./{*}Properties/{*}PublisherDisplayName') == meta['publisher_display_name']
            and 'runFullTrust' in {x.get('Name') for x in manifest.findall('./{*}Capabilities/*')}
            and 'windows.fileExplorerContextMenus' in {x.get('Category') for x in manifest.findall('.//{*}Extension')}
            and {x.get('Language') for x in manifest.findall('./{*}Resources/{*}Resource')} == LANGUAGES,
            'Unexpected MSIX identity, channel, language, capability or shell registration')
    return package


def release_notes(tag, root=ROOT):
    result = {}
    for lang in SOURCES:
        name = 'CHANGELOG' + ('' if lang == 'en-US' else '.' + lang) + '.md'
        text = (root / name).read_text(encoding='utf-8')
        sections = re.split('(?m)^## ' + re.escape(tag[1:]) + r'[ \t]*$', text)
        require(len(sections) == 2, 'Missing or duplicate changelog section for ' + lang)
        lines = sections[1].split('\n## ', 1)[0].splitlines()
        notes = '\n'.join(line.strip() for line in lines if line.startswith('- '))
        require(notes, 'Missing release notes for ' + lang)
        result[lang] = listing['check_text']('ReleaseNotes', notes, 1500)
    return result


def path(lang, filename):
    return f'{lang}/promotional/{filename}'


def files_for_count(count):
    require(count in (len(FILES), len(PUBLICATION_FILES)), 'Expected four or eight desktop screenshots')
    return PUBLICATION_FILES[:count]


def material_files(data):
    inventories = []
    for lang in SOURCES:
        prefix = lang + '/promotional/'
        names = {name[len(prefix):] for name in data if name.startswith(prefix) and name.lower().endswith('.png')}
        files = files_for_count(len(names))
        require(names == set(files), 'Unexpected artwork inventory ' + lang)
        inventories.append(files)
    require(all(files == inventories[0] for files in inventories), 'Mixed screenshot counts across languages')
    return inventories[0]


def catalog_files(catalog):
    require(set(catalog) == LANGUAGES, 'Catalog locale inventory differs')
    counts = {len(items) for items in catalog.values()}
    require(len(counts) == 1, 'Mixed public screenshot counts')
    return files_for_count(counts.pop())


def captions(data, lang, files=None):
    prefix = lang + '/text/'
    options = []
    if prefix + 'scenes.json' in data:
        scenes = json.loads(data[prefix + 'scenes.json'])
        selected = files or files_for_count(len(scenes['screenshot_captions']))
        require(scenes['platform'] == 'windows' and scenes['language'] == lang and
                set(scenes['screenshot_captions']) == set(PUBLICATION_SCENES[:len(selected)]), 'Wrong scene identity ' + lang)
        options.append([scenes['screenshot_captions'][s] for s in PUBLICATION_SCENES[:len(selected)]])
    if prefix + 'screenshot-captions.csv' in data:
        rows = list(csv.reader(io.StringIO(data[prefix + 'screenshot-captions.csv'].decode('utf-8-sig'))))
        require(rows[0] == ['filename', 'caption'] and all(len(row) == 2 for row in rows)
                and [row[0] for row in rows[1:]] == list(files or files_for_count(len(rows)-1)), 'Caption order mismatch ' + lang)
        options.append([row[1] for row in rows[1:]])
    require(options and options[0] == options[-1] and all(
        listing['check_text']('caption', item, 200).strip() for item in options[0]), 'Missing or conflicting captions ' + lang)
    return options[0]


def materials(data):
    manifest = json.loads(data['manifest.json'])
    require(manifest.get('status') != 'backgrounds-only' and set(manifest['captured_languages']) == LANGUAGES
            and manifest.get('platform', 'windows') == 'windows', 'Incomplete Windows artwork')
    inventory = {i['file']: i for i in manifest.get('assets', manifest.get('files', []))}
    for name, value in data.items():
        if name not in ('manifest.json', 'SHA256SUMS.txt'):
            require(inventory[name]['sha256'] == digest(value) and inventory[name]['bytes'] == len(value),
                    'Artwork or copy differs from manifest ' + name)
    files = material_files(data)
    result = {}
    for lang in SOURCES:
        fields = {}
        for key, filename in COPY.items():
            value = data[f'{lang}/text/{filename}.txt'].decode('utf-8-sig').strip()
            require(value, 'Empty Store field ' + key)
            fields[key] = value.splitlines() if key in ('features', 'keywords') else value
        for key, limit in (('description', 10000), ('shortDescription', 270), ('copyrightAndTrademarkInfo', 200)):
            listing['check_text'](key, fields[key], limit)
        for key, slots, limit in (('features', 10, 200), ('keywords', 7, 40)):
            require(len(fields[key]) == slots and all(listing['check_text'](key, x, limit).strip()
                    for x in fields[key]), 'Invalid ' + key + ' for ' + lang)
        images = []
        for filename, title in zip(files, captions(data, lang, files)):
            name = path(lang, filename)
            png = data[name]
            require(png[:16] == b'\x89PNG\r\n\x1a\n\0\0\0\rIHDR' and png[16:24] == struct.pack('>II', 1920, 1080)
                    and png.endswith(b'IEND\xaeB\x60\x82') and len(png) <= 5_000_000, 'Invalid Store PNG ' + name)
            require(inventory[name].get('language', lang) == lang, 'Wrong artwork language')
            images.append({'caption': title, 'sha256': digest(png)})
        result[lang] = (fields, images)
    return result


def catalog_images(product, lang, *, include_uri=False):
    props = product['LocalizedProperties'][0]
    require(props['Language'].lower() == lang.lower(), 'Store language fallback for ' + lang)
    desktop = [i for i in props['Images'] if i['ImagePurpose'] == 'Screenshot'
               and (i.get('ImagePositionInfo') or '').startswith('Desktop/')]
    desktop.sort(key=lambda i: i['ImagePositionInfo'])
    require(len(desktop) in (len(FILES), len(PUBLICATION_FILES)) and
            [i['ImagePositionInfo'] for i in desktop] == [f'Desktop/{i}' for i in range(len(desktop))],
            'Missing or duplicated Store positions for ' + lang)
    return [{'caption': i['Caption'], 'sha256': base64.b64decode(i['UnscaledImageSHA256Hash'], validate=True).hex(),
             **({'uri': i['Uri']} if include_uri else {})}
            for i in desktop]


def shots(base):
    return [i for i in base['images'] if i['imageType'] == 'Screenshot' and i['fileStatus'] != 'PendingDelete']


def ordered(base, lang, code, files=None):
    images = shots(base)
    files = files or files_for_count(len(images))
    require([i['fileName'].replace('\\', '/') for i in images] == [path(lang, f) for f in files]
            and all(i['description'].strip() for i in images), 'Wrong screenshot language, order or caption ' + code)
    return images


def prepare(before, version, package, notes, data, catalog):
    require(before['status'] == 'Published' and len(before['applicationPackages']) == 1, 'Invalid Store baseline')
    previous = before['applicationPackages'][0]
    require(previous['fileStatus'] == 'Uploaded' and 'runFullTrust' in previous['capabilities']
            and set(previous['languages']) == LANGUAGES, 'Unexpected baseline package')
    require(set(before['listings']) == set(MAPPING) and set(catalog) == LANGUAGES, 'Locale inventory differs')
    baseline_files = catalog_files(catalog)
    managed = materials(data) if data else {}
    desired_files = material_files(data) if data else baseline_files
    require(len(desired_files) >= len(baseline_files), 'Refusing to remove published screenshots')
    expected = copy.deepcopy(before)
    expected['targetPublishMode'] = 'Immediate'
    upload = {}
    if package:
        require(build_number(version) > build_number(previous['version']), 'Store build must increase')
        filename = f'xdzip-windows-x64-{version}.msix'
        upload[filename] = package
        expected['applicationPackages'] = [dict(previous, fileStatus='PendingDelete'),
            dict(fileName=filename, fileStatus='PendingUpload', minimumDirectXVersion='None', minimumSystemRam='None')]
        require(expected['notesForCertification'].count(previous['version']) == 1, 'Review certification notes')
        expected['notesForCertification'] = expected['notesForCertification'].replace(previous['version'], version)
        require(set(notes) == LANGUAGES, 'Missing localized release notes')
    else:
        require(previous['version'] == version, 'Listing-only version differs from published package')
    public = {}
    changed = []
    for code, lang in MAPPING.items():
        base = expected['listings'][code]['baseListing']
        current = ordered(base, lang, code, baseline_files)
        require(all(i['fileStatus'] == 'Uploaded' for i in current), 'Unsettled baseline images')
        require([x['description'] for x in current] == [x['caption'] for x in catalog[lang]],
                'Public/Partner Center captions disagree ' + code)
        if package:
            base['releaseNotes'] = notes[lang]
        public[lang] = catalog[lang]
        if managed:
            fields, images = managed[lang]
            public[lang] = images
            base.update(fields)
            replacements = []
            removed = []
            for n, (new, filename) in enumerate(zip(images, desired_files, strict=True)):
                old = current[n] if n < len(current) else None
                if old and new['sha256'] == catalog[lang][n]['sha256']:
                    replacements.append(dict(old, description=new['caption']))
                else:
                    name = path(lang, filename)
                    upload[name] = data[name]
                    replacements.append(dict(fileName=name, fileStatus='PendingUpload',
                                             imageType='Screenshot', description=new['caption']))
                    if old:
                        removed.append(dict(old, fileStatus='PendingDelete'))
            images_in_order = iter(replacements[:len(current)])
            revised = [next(images_in_order) if i['imageType'] == 'Screenshot' else i for i in base['images']]
            end = max(n for n, i in enumerate(revised) if i['imageType'] == 'Screenshot') + 1
            base['images'] = revised[:end] + replacements[len(current):] + revised[end:] + removed
        if expected['listings'][code] != before['listings'][code]:
            changed.append(code)
    return expected, upload, public, changed


def build_number(version):
    match = re.fullmatch(r'1\.0\.([1-9][0-9]{0,4})\.0', version)
    require(match and int(match[1]) <= 65535, 'Invalid XDZip package version')
    return int(match[1])


def archive_bytes(upload):
    stream = io.BytesIO()
    with ZipFile(stream, 'w') as archive:
        for name in sorted(upload):
            archive.writestr(ZipInfo(name), upload[name])
    return stream.getvalue()


def payload(submission):
    result = copy.deepcopy(submission)
    for k in ('id', 'status', 'statusDetails', 'friendlyName', 'fileUploadUrl'):
        result.pop(k, None)
    result['pricing'].pop('isAdvancedPricingModel', None)
    return result


# App submission PUT fields documented by the Microsoft Store submission API.
# Keep response-only fields in the evidence model, not the request.
UPDATE_FIELDS = (
    'applicationCategory', 'pricing', 'visibility', 'targetPublishMode', 'targetPublishDate',
    'listings', 'hardwarePreferences', 'automaticBackupEnabled', 'canInstallOnRemovableMedia',
    'isGameDvrEnabled', 'gamingOptions', 'hasExternalInAppProducts', 'meetAccessibilityGuidelines',
    'notesForCertification', 'applicationPackages', 'packageDeliveryOptions', 'enterpriseLicensing',
    'allowMicrosoftDecideAppAvailabilityToFutureDeviceFamilies', 'allowTargetFutureDeviceFamilies', 'trailers',
)
PACKAGE_UPDATE_FIELDS = ('fileName', 'fileStatus', 'minimumDirectXVersion', 'minimumSystemRam')


def update_payload(draft, baseline, expected):
    """Apply the pinned plan to the latest verified clone and serialize a PUT."""
    require(clone_matches(draft, baseline), 'Draft changed before staging')
    current = payload(draft)
    old, new = payload(baseline), payload(expected)
    changed = {key for key in old.keys() | new.keys() if old.get(key) != new.get(key)}
    require(changed <= set(UPDATE_FIELDS) and changed <= new.keys(), 'Plan includes unsupported PUT fields')
    for key in changed - {'listings', 'applicationPackages'}:
        current[key] = new[key]
    if 'applicationPackages' in changed:
        previous, = current['applicationPackages']
        retired, replacement = new['applicationPackages']
        require(retired == dict(old['applicationPackages'][0], fileStatus='PendingDelete')
                and set(replacement) == set(PACKAGE_UPDATE_FIELDS)
                and replacement['fileStatus'] == 'PendingUpload', 'Unexpected package replacement')
        # The complete existing package record, including its assigned ID, was
        # accepted by Partner Center for the last successful package replacement.
        previous['fileStatus'] = 'PendingDelete'
        current['applicationPackages'].append(replacement)
    if 'listings' in changed:
        for locale, desired in new['listings'].items():
            original = old['listings'][locale]
            if desired != original:
                # Preserve the live locale record, including its screenshot IDs.
                target = current['listings'][locale]['baseListing']
                for key, value in desired['baseListing'].items():
                    if value != original['baseListing'].get(key):
                        target[key] = value
                require(current['listings'][locale] == desired, 'Plan alters unsupported listing properties')
    current.pop('packageUploadUrl', None)
    for row in current['applicationPackages']:
        require(row.get('fileName') and row.get('fileStatus'), 'Package PUT requires a file name and state')
        for key in ('minimumDirectXVersion', 'minimumSystemRam'):
            row[key] = row.get(key) or 'None'
    return current


def clone_matches(draft, before):
    actual, expected = payload(draft), payload(before)
    if len(actual['applicationPackages']) == 1 and 'targetPlatform' not in actual['applicationPackages'][0]:
        expected['applicationPackages'][0].pop('targetPlatform', None)
    return actual == expected


def normalize(submission, published=False):
    result = payload(submission)
    for code, entry in result['listings'].items():
        base = entry['baseListing']
        ordered(base, MAPPING[code], code)
        base['images'] = [i for i in base['images'] if i['fileStatus'] != 'PendingDelete']
        for image in base['images']:
            if published:
                require(image['fileStatus'] == 'Uploaded', 'Image not published ' + code)
            else:
                require(image['fileStatus'] in ('PendingUpload', 'Uploaded'), 'Invalid image state')
            image.pop('id', None)
            image.pop('fileStatus')
    result.pop('applicationPackages')
    return result


def expected_table(expected):
    codes = sorted(MAPPING)
    rows = []
    for code in codes:
        base = expected['listings'][code]['baseListing']
        values = {field: base.get(k) or '' for field, k in PROPERTIES.items()}
        for key, prefix, count in [('features', 'Feature', 20), ('keywords', 'SearchTerm', 7)]:
            values.update({prefix + str(n + 1): v for n, v in enumerate((base[key] + [''] * count)[:count])})
        values.update({f'DesktopScreenshotCaption{n+1}': image['description'] for n, image in enumerate(shots(base))})
        if not rows:
            rows = [[key, key, 'text', ''] for key in values]
        for row in rows:
            row.append(values[row[0]])
    return ['Field', 'ID', 'Type', 'default', *codes], rows, {code: n + 4 for n, code in enumerate(codes)}


def gate(expected, draft, submission_id):
    require(draft['status'] == 'PendingCommit' and draft['id'] == submission_id, 'Unexpected draft state')
    require(not draft['statusDetails']['errors'], 'Partner Center reported errors')
    original, actual = expected['applicationPackages'], draft['applicationPackages']
    # Partner Center omits the read-only targetPlatform on draft package records.
    previous = original[0].copy()
    if actual and 'targetPlatform' not in actual[0]:
        previous.pop('targetPlatform', None)
    require(len(actual) == len(original),
            f'Draft package count differs (expected {len(original)}, got {len(actual)})')
    changed = [key for key in sorted(set(actual[0]) | set(previous))
               if actual[0].get(key) != previous.get(key) or (key in actual[0]) != (key in previous)]
    require(not changed, 'Baseline package changed: ' + ', '.join(changed))
    if len(original) == 2:
        require(all(actual[1].get(k) == v for k, v in original[1].items()), 'New package differs')
    require(set(draft['listings']) == set(MAPPING), 'Draft locale mismatch')
    for code in MAPPING:
        images = draft['listings'][code]['baseListing']['images']
        intended = expected['listings'][code]['baseListing']['images']
        def image_state(items):
            return sorted((i['fileName'], i['fileStatus'], i.get('id', '') if i['fileStatus'] != 'PendingUpload'
                           else '') for i in items)
        require(image_state(images) == image_state(intended), 'Unexpected image changes ' + code)
    active = copy.deepcopy(draft)
    for entry in active['listings'].values():
        base = entry['baseListing']
        base['images'] = [i for i in base['images'] if i['fileStatus'] != 'PendingDelete']
    report = listing['api_report'](expected_table(expected), active, submission_id,
                                   files=files_for_count(len(shots(next(iter(expected['listings'].values()))['baseListing']))))
    require(not report['differences'], 'Store listing mismatch ' +
            ', '.join(issue['locale'] + '/' + issue['field'] for issue in report['sample'][:4]))
    require(normalize(draft) == normalize(expected), 'Unexpected Store configuration or metadata change')
    return report
