/* End-to-end export checks use synthetic PNG fixtures, never product screenshots. */
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const assert = require('node:assert/strict');
const {spawnSync} = require('node:child_process');
const sharp = require('./windows-store-sharp.cjs');
const root = path.resolve(__dirname, '..');
const languages = require('../resources/ui-languages.json').languages.map(item => item.id);
const scenes = ['01-welcome', '02-create', '03-preview', '04-workspace'];
const eightScenes = require('../specs/marketing/windows-store.json').publication_scenes;
const {paired_scenes: paired} = require('../specs/marketing/eight-scene-artwork.json');
const hash = data => crypto.createHash('sha256').update(data).digest('hex');
const {readComposition, compose} = require('./marketing-platform-composite.cjs');
const windows = require('./marketing-windows-source.cjs');
const readPixel = async (png, left, top) =>
  [...await sharp(png).extract({left, top, width: 1, height: 1}).ensureAlpha().raw().toBuffer()];
const run = (platform, args, success = true) => {
  const result = spawnSync(process.execPath, [path.join(root, 'scripts', `build-${platform}-store-assets.cjs`), ...args], {encoding: 'utf8'});
  if (success) assert.equal(result.status, 0, result.stderr);
  else assert.notEqual(result.status, 0, 'invalid input should fail');
};

async function checkWindowsSource(base) {
  const body = '<rect width="737" height="544" fill="white"/><rect width="737" height="44" fill="red"/>' +
    '<rect x="109" y="261" width="255" height="14" fill="#141827"/><rect x="43" y="430" width="80" height="64" fill="#669933"/>';
  const bytes = await sharp(Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="737" height="544">${body}</svg>`)).png().toBuffer();
  const entry = {file: 'fixture.png', layer: 'subject', width: 737, height: 544, sha256: hash(bytes)};
  const input = {bytes, entry, build: {source: {revision: 'a'.repeat(40)}, product_sha256: 'b'.repeat(64)}};
  const gallery = {manifest_sha256: 'c'.repeat(64), languages: ['en-US'], byScene: new Map(
    ['01-welcome', '02-create', '05-dual-pane', '06-search', '07-extract', '08-check'].map(scene => [`en-US/${scene}`, input]))};
  const region = {source_sha256: entry.sha256, boxes: [[104, 253, 280, 29]]};
  const regions = {'01-welcome': {...region, boxes: [[5, 50, 45, 24], [54, 50, 45, 24]]},
    '02-create': region, '05-dual-pane': region, '06-search': {...region, boxes: Array(3).fill(region.boxes[0])},
    '07-extract': region, '08-check': region};
  const profile = path.join(base, 'windows-regions.json');
  const content = {schema_version: 1, source_receipt_sha256: gallery.manifest_sha256, regions: {'en-US': regions}};
  fs.writeFileSync(profile, JSON.stringify(content));
  const measured = windows.readRegions(profile, gallery);
  assert.throws(() => windows.readRegions(profile, {...gallery, manifest_sha256: 'd'.repeat(64)}), /measured Windows regions/);
  for (const target of ['macos', 'linux']) {
    const result = await windows.compose(input, target, 'en-US', '02-create', measured.regions['en-US']['02-create']);
    assert.deepEqual([result.source_platform, result.target_platform, result.height], ['windows', target, 548]);
    assert.equal(result.text_regions[0].label, target === 'macos' ? '/private/tmp/xdzip-demo' : '/tmp/xdzip-demo');
    assert.deepEqual(await readPixel(result.png, 60, 450), [102, 153, 51, 255]);
    assert.equal(result.source_sha256, entry.sha256);
  }
  await assert.rejects(windows.compose(input, 'macos', 'en-US', '02-create', {...region, boxes: [[109, 253, 280, 29]]}),
    /Measured text region clips adjacent content/);
}

async function checkCrossPlatform(base) {
  const regions = {shortcuts: [[539, 656, 131, 30], [1163, 656, 130, 30]], path: [228, 942, 510, 40]};
  const receipt = Buffer.from('test capture receipt');
  const source = {manifest: receipt, session: {platform: 'macos', reported_native_scale: 2,
    identity: {source_revision: 'a'.repeat(40), dirty: false}, images: Array(40).fill(null)}};
  const profile = path.join(base, 'regions.json');
  const map = {schema_version: 1, source_receipt_sha256: hash(receipt),
    regions: Object.fromEntries(languages.map(language => [language, regions]))};
  fs.writeFileSync(profile, JSON.stringify(map));
  const composition = readComposition(profile, source, languages);
  assert.throws(() => readComposition(profile, {...source, manifest: Buffer.from('unrelated')}, languages), /measured region map/);
  const alternateReceipt = Buffer.from('alternate receipt');
  const alternate = {...source, manifest: alternateReceipt, byScene: new Map([['en-US/04-workspace', {}]])};
  map.alternate_capture = {source_receipt_sha256: hash(alternateReceipt), scenes: [{language: 'en-US', scene: '04-workspace'}]};
  fs.writeFileSync(profile, JSON.stringify(map));
  assert.throws(() => readComposition(profile, source, languages), /Declare both/);
  assert.deepEqual([...readComposition(profile, source, languages, alternate).alternateScenes], ['en-US/04-workspace']);
  map.alternate_capture.scenes.push({language: 'en-US', scene: '01-welcome'});
  fs.writeFileSync(profile, JSON.stringify(map));
  assert.throws(() => readComposition(profile, source, languages, alternate), /Invalid or duplicate/);

  async function input(width, height, layers) {
    const svg = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}">${layers}</svg>`);
    const bytes = await sharp(svg).png().toBuffer();
    return {bytes, entry: {width, height, sha256: hash(bytes)}};
  }
  const main = await input(2048, 1244, '<rect width="2048" height="1244" fill="white"/>' +
    '<rect width="2048" height="96" fill="#F7F8FA"/><rect x="16" y="24" width="36" height="36" fill="red"/>' +
    '<rect x="430" y="530" width="520" height="200" fill="#0058FF"/>' +
    '<rect x="550" y="666" width="18" height="13" fill="white"/><rect x="1170" y="666" width="18" height="13" fill="#626B86"/>' +
    '<rect x="800" y="900" width="80" height="80" fill="#669933"/>');
  const create = await input(982, 1536, '<rect width="982" height="1536" fill="white"/>' +
    '<rect width="982" height="64" fill="red"/><rect x="245" y="953" width="255" height="15" fill="#141827"/>');
  const derived = [];
  for (const target of ['windows', 'linux']) {
    const welcome = await compose(main, composition, target, 'en-US', '01-welcome');
    assert.deepEqual([welcome.width, welcome.height, welcome.output_scale], [1536, 933, 1.5]);
    assert.equal(welcome.method, 'cross-platform-composite');
    assert.equal(welcome.target_platform, target);
    assert.equal(welcome.source_sha256, main.entry.sha256);
    assert.deepEqual(await readPixel(welcome.png, 32, 33), [247, 248, 250, 255]);
    assert.deepEqual(await readPixel(welcome.png, 626, 700), [102, 153, 51, 255]);
    derived.push(welcome);
    const dialog = await compose(create, composition, target, 'en-US', '02-create');
    assert.deepEqual([dialog.width, dialog.height, dialog.header_pixels], [737, 1152, 48]);
    assert.equal(dialog.titlebar, 'synthetic-native-decoration');
    assert.notDeepEqual(await readPixel(dialog.png, 280, 33), [255, 0, 0, 255]);
  }
  assert.notEqual(derived[0].sha256, derived[1].sha256);
  const invalid = {...composition, regions: {'en-US': {...regions, shortcuts: [[0, 0, 8, 8], regions.shortcuts[1]]}}};
  await assert.rejects(compose(main, invalid, 'windows', 'en-US', '01-welcome'), /outside/);
  const pathRegion = [760, 870, 700, 120];
  const eight = {...composition, eightScenes: true, regions: {'en-US': {...regions,
    demo_paths: {'05-dual-pane': [{box: pathRegion, suffix: 'Field notes.zip'}]}}}};
  const replaced = await compose(main, eight, 'windows', 'en-US', '05-dual-pane');
  assert.deepEqual(replaced.demo_path_regions, [{box: pathRegion, target: 'C:\\Demo\\xdzip\\Field notes.zip'}]);
  assert.deepEqual(await readPixel(replaced.png, 626, 725), [255, 255, 255, 255]);
  const occluded = await input(2048, 1244, '<rect width="2048" height="1244" fill="white"/>' +
    '<rect x="400" y="152" width="260" height="60" fill="#142036"/>');
  await assert.rejects(compose(occluded, composition, 'windows', 'en-US', '04-workspace'), /breadcrumb tooltip/);
  return {regions, main, create};
}

async function checkEightScenes(base, {regions, main, create}) {
  const inputDir = path.join(base, 'eight-captures');
  const pngInput = async (width, height, background) => {
    const bytes = await sharp({create: {width, height, channels: 3, background}}).png().toBuffer();
    return {bytes, entry: {width, height, sha256: hash(bytes)}};
  };
  const viewer = await pngInput(1728, 1120, '#F7F8FA');
  const extract = await pngInput(982, 900, '#FFFFFF');
  const check = await pngInput(982, 1220, '#FFFFFF');
  const audit = {dpr: 2, width: 864, height: 560, nodes: [
    {path: '0', name: 'archiveTitlebar', x: 0, y: 0, width: 864, height: 48},
    {path: '0/0', class: 'QQuickRowLayout'},
    {path: '0/0/0', class: 'QQuickItem', x: 78, y: 12, width: 79, height: 24},
    {path: '0/0/1', class: 'QQuickText', x: 169, y: 16, width: 470, height: 16,
      contentWidth: 85, text: 'Demo.png', fontPixelSize: 12},
    {path: '0/0/2', class: 'ViewerButton', name: 'entryExport', x: 740, y: 10, width: 28},
    {path: '0/0/3', class: 'ViewerButton', name: 'entryMore', x: 810, y: 10, width: 28},
  ].map(node => ({...node, visible: true}))};
  const subject = {'02-create': create, '03-preview': viewer, '04-workspace': viewer, '07-extract': extract, '08-check': check};
  const session = {schema_version: 1, platform: 'macos', complete: true, provenance: 'operator-supplied',
    capture_method: 'interactive-window', reported_native_scale: 2, scenes: eightScenes, images: [],
    identity: {version: '0.22.19', build: 101, revision: 'a'.repeat(12), source_revision: 'a'.repeat(40),
      dirty: false, executable_sha256: 'b'.repeat(64)}};
  for (const language of languages) for (const scene of eightScenes) {
    for (const layer of paired[scene] ? ['background', 'subject'] : ['subject']) {
      const fixture = layer === 'background' ? main : subject[scene] ?? main;
      const file = `${language}/${scene}${layer === 'background' ? '-back' : ''}.png`;
      fs.mkdirSync(path.join(inputDir, language), {recursive: true});
      fs.writeFileSync(path.join(inputDir, file), fixture.bytes);
      session.images.push({language, scene, layer, file, ...fixture.entry});
    }
  }
  const receiptPath = path.join(inputDir, 'capture-session.json');
  const write = data => fs.writeFileSync(receiptPath, JSON.stringify(data));
  write({...session, images: session.images.slice(1)});
  const {capturesFor} = require('./build-platform-store-assets.cjs');
  assert.throws(() => capturesFor({captures: inputDir, platform: 'macos'}), /incomplete/);
  const mapPath = path.join(base, 'eight-regions.json');
  write(session);
  const sourceHash = hash(fs.readFileSync(receiptPath));
  const viewerMeasurement = {source_sha256: viewer.entry.sha256, audit};
  const measured = {schema_version: 1, source_receipt_sha256: sourceHash,
    regions: Object.fromEntries(languages.map(language => [language, {...regions, viewers: {
      '03-preview': viewerMeasurement, '04-workspace': viewerMeasurement,
    }}]))};
  fs.writeFileSync(mapPath, JSON.stringify(measured));
  assert.equal(capturesFor({captures: inputDir, platform: 'macos'}).byScene.size, 120);
  const workflows = [
    ['windows', ['--composite-from-macos', inputDir, '--composition-layout', mapPath], 80],
    ['linux', ['--composite-from-macos', inputDir, '--composition-layout', mapPath], 80],
    ['macos', ['--captures', inputDir], 8],
    ['linux', ['--captures', inputDir], 8],
  ];
  for (const [target, args, count] of workflows) {
    const native = count === 8;
    if (native) write({...session, platform: target, images: session.images.filter(item => item.language === 'en-US')});
    const output = path.join(base, `eight-${target}-${native ? 'native' : 'derived'}`);
    run(target, [...args, '--output', output]);
    const manifest = JSON.parse(fs.readFileSync(path.join(output, 'manifest.json')));
    assert.equal(manifest.status, native ? 'operator-supplied-captures' : 'cross-platform-composites');
    assert.deepEqual(manifest.scenes, eightScenes);
    assert.equal(manifest.assets.filter(item => item.role === 'combined-artwork').length, count);
    assert.equal(manifest.assets.filter(item => item.role.endsWith('screenshot')).length, count);
    assert.equal(manifest.assets.filter(item => item.role === 'original-capture').length, native ? 12 : 0);
    const layer = scene => manifest.transformations.find(item => item.file === `en-US/screenshots/${scene}.png`);
    for (const scene of Object.keys(paired)) {
      const item = layer(scene);
      assert.deepEqual(item.windows.map(window => window.layer), ['background','subject']);
      const [back, front] = item.windows;
      assert.equal(front.x + front.width - back.x - back.width, paired[scene] === 'viewer' ? 192 : 61);
      assert.ok(Math.abs(front.y + front.height - back.y - back.height) >= 42);
    }
    if (!native) {
      assert.equal(layer('07-extract').windows[1].header_pixels, 48);
      assert.equal(layer('08-check').windows[1].source_sha256, check.entry.sha256);
      const shot = fs.readFileSync(path.join(output, 'en-US/screenshots/04-workspace.png'));
      assert.equal((await readPixel(shot, 0, 0))[3], 0);
      const promotional = await sharp(path.join(output, 'en-US/promotional/08-check-1920x1080.png')).metadata();
      assert.deepEqual([promotional.width, promotional.height], [1920, 1080]);
    }
    console.log(`Verified ${target} ${native ? 'native' : 'Mac-derived'} eight-scene export (${count} pairs).`);
  }
}

(async () => {
  fs.mkdirSync(path.join(root, 'build'), {recursive: true});
  const base = fs.mkdtempSync(path.join(root, 'build', 'test-platform-export-'));
  try {
    const fixtures = await checkCrossPlatform(base);
    await checkWindowsSource(base);
    if (process.argv.includes('--geometry-only')) return;
    await checkEightScenes(base, fixtures);
    const fixture = await sharp({create: {width: 800, height: 500, channels: 4, background: '#abcdef'}}).png().toBuffer();
    for (const platform of ['macos', 'linux']) {
      const input = path.join(base, `${platform}-captures`);
      const records = [];
      for (const lang of languages) for (const scene of scenes) {
        const name = `${lang}/${scene}.png`;
        fs.mkdirSync(path.join(input, lang), {recursive: true});
        fs.writeFileSync(path.join(input, name), fixture);
        records.push({language: lang, scene, file: name, width: 800, height: 500, sha256: hash(fixture)});
      }
      const session = {schema_version: 1, platform, complete: true, provenance: 'operator-supplied', capture_method: 'interactive-window',
        identity: {version: 'test', build: 1, revision: 'a'.repeat(12), source_revision: 'a'.repeat(40), dirty: false, executable_sha256: 'b'.repeat(64)}, images: records};
      fs.writeFileSync(path.join(input, 'capture-session.json'), JSON.stringify(session));
      const readCapture = require('./build-platform-store-assets.cjs').capturesFor;
      const subset = {...session, images: session.images.filter(entry => entry.language === 'ja-JP')};
      fs.writeFileSync(path.join(input, 'capture-session.json'), JSON.stringify(subset));
      assert.equal(readCapture({platform, captures: input}).byScene.size, 4);
      subset.images.pop();
      fs.writeFileSync(path.join(input, 'capture-session.json'), JSON.stringify(subset));
      assert.throws(() => readCapture({platform, captures: input}), /Incomplete|incomplete/);
      const framedSession = {...session, capture_method:'existing-png', images: session.images.filter(entry => entry.language === 'ja-JP')};
      fs.writeFileSync(path.join(input, 'capture-session.json'), JSON.stringify(framedSession));
      run(platform, ['--captures', input, '--output', path.join(base, `${platform}-undeclared`)], false);
      const framedOutput = path.join(base, `${platform}-framed`);
      run(platform, ['--captures', input, '--output', framedOutput, '--create-client-only']);
      const frameManifest = JSON.parse(fs.readFileSync(path.join(framedOutput, 'manifest.json')));
      assert.equal(frameManifest.status, 'operator-supplied-with-composites');
      assert.equal(frameManifest.transformations.length, 1);
      assert.equal(frameManifest.transformations[0].method, 'synthetic-operation-titlebar');
      const framed = fs.readFileSync(path.join(framedOutput, 'ja-JP/screenshots/02-create.png'));
      const frameInfo = await sharp(framed).metadata();
      assert.deepEqual([frameInfo.width, frameInfo.height], [800, 548]);
      assert.deepEqual(await sharp(framed).extract({left:0,top:48,width:800,height:500}).ensureAlpha().raw().toBuffer(),
                       await sharp(fixture).ensureAlpha().raw().toBuffer());
      assert.deepEqual(fs.readFileSync(path.join(framedOutput, 'capture-source/ja-JP/02-create.png')), fixture);
      const scaledSession = {...framedSession, reported_native_scale: 2};
      fs.writeFileSync(path.join(input, 'capture-session.json'), JSON.stringify(scaledSession));
      const scaledOutput = path.join(base, `${platform}-scaled`);
      run(platform, ['--captures', input, '--output', scaledOutput, '--create-window']);
      const scaledMeta = await sharp(path.join(scaledOutput, 'ja-JP/screenshots/01-welcome.png')).metadata();
      assert.deepEqual([scaledMeta.width, scaledMeta.height], [600, 375]);
      assert.deepEqual(fs.readFileSync(path.join(scaledOutput, 'capture-source/ja-JP/01-welcome.png')), fixture);
      fs.writeFileSync(path.join(input, 'capture-session.json'), JSON.stringify(session));
      const output = path.join(base, `${platform}-export`);
      run(platform, ['--captures', input, '--output', output]);
      const manifest = JSON.parse(fs.readFileSync(path.join(output, 'manifest.json')));
      assert.equal(manifest.platform, platform);
      assert.equal(manifest.status, 'operator-supplied-captures');
      const banners = manifest.assets.filter(asset => asset.role === 'featured-banner');
      assert.equal(banners.length, platform === 'linux' ? 1 : 0);
      if (banners.length) {
        const [banner] = banners;
        assert.equal(banner.file, 'snap-store/featured-banner.png');
        assert.equal(banner.language, 'shared');
        const {format, width, height} = await sharp(path.join(output, banner.file)).metadata();
        assert.deepEqual([format, width, height], ['png', 1440, 480]);
        assert.ok(banner.bytes <= 2_000_000);
      }
      for (const lang of languages) for (const scene of scenes) {
        assert.deepEqual(fs.readFileSync(path.join(output, lang, 'screenshots', `${scene}.png`)), fixture);
        assert.deepEqual(fs.readFileSync(path.join(output, 'capture-source', lang, `${scene}.png`)), fixture);
        for (const type of ['backgrounds', 'promotional', 'feature-illustrations'])
          assert.ok(fs.existsSync(path.join(output, lang, type, `${scene}-1920x1080.png`)));
      }
      const lines = fs.readFileSync(path.join(output, 'SHA256SUMS.txt'), 'utf8').trim().split('\n');
      for (const line of lines) {
        const match = /^([0-9a-f]{64})  (.+)$/.exec(line);
        assert.ok(match);
        assert.equal(hash(fs.readFileSync(path.join(output, match[2]))), match[1]);
      }
      assert.equal(lines.length, manifest.assets.length + 1);
      run(platform, ['--captures', input, '--output', output], false);
      session.platform = platform === 'macos' ? 'linux' : 'macos';
      fs.writeFileSync(path.join(input, 'capture-session.json'), JSON.stringify(session));
      run(platform, ['--captures', input, '--output', path.join(base, platform + '-wrong')], false);
      session.platform = platform;
      session.images[0].sha256 = '0'.repeat(64);
      fs.writeFileSync(path.join(input, 'capture-session.json'), JSON.stringify(session));
      run(platform, ['--captures', input, '--output', path.join(base, platform + '-tampered')], false);
      assert.ok(!fs.existsSync(path.join(base, platform + '-tampered')));
    }
    const output = path.join(base, 'background-only');
    run('macos', ['--output', output, '--4k']);
    const manifest = JSON.parse(fs.readFileSync(path.join(output, 'manifest.json')));
    assert.equal(manifest.status, 'backgrounds-only');
    assert.equal(manifest.capture, null);
    assert.ok(fs.existsSync(path.join(output, 'zh-CN/backgrounds/01-welcome-3840x2160.png')));
    assert.ok(!fs.existsSync(path.join(output, 'zh-CN/promotional')));
    console.log('Platform export tests passed (synthetic fixtures).');
  } finally { fs.rmSync(base, {recursive: true, force: true}); }
})().catch(error => { console.error(error); process.exitCode = 1; });
