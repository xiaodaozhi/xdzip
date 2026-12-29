/* Make target-styled window layers from the verified native Windows gallery. */
const fs = require('node:fs');
const path = require('node:path');
const sharp = require('./windows-store-sharp.cjs');
const {hash} = require('./windows-store-image-utils.cjs');
const {frameClient} = require('./marketing-window-frame.cjs');
const {patchText} = require('./marketing-platform-composite.cjs');
const {main} = require('../specs/visual/layout-scale.json');
const {light} = require('../specs/visual/tokens.json');
const {source_geometry: geo} = require('../specs/visual/qt-main-reference.json');
const {source: layout, targets} = require('../specs/marketing/cross-platform-frames.json');
const {publication_scenes: scenes} = require('../specs/marketing/windows-store.json');
const {paired_scenes: paired} = require('../specs/marketing/eight-scene-artwork.json');
const scale = require('../specs/capture/marketing-screenshot-scale.json').physical_pixels_per_qt_logical_pixel;
const px = value => Math.round(value * scale);
const den = main.source_to_logical[0] / main.source_to_logical[1];
const nativeTitlePixels = 44; // Measured at 150% on the approved Windows operation windows.
const controls = ['minimize', 'maximize', 'close'];
const glyphPath = name => path.join(__dirname, '..', 'design/assets/png/light', name + '@2x.png');
const svg = (w, h, body) => Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}">${body}</svg>`);
const textScenes = {'01-welcome': 2, '02-create': 1, '05-dual-pane': 1, '06-search': 3, '07-extract': 1, '08-check': 1};

function readGallery(directory, languages) {
  function readSafe(name) {
    const target = path.join(directory, name);
    const info = fs.statSync(target);
    if (fs.realpathSync(target) !== target || !info.isFile() || info.size > 32 * 1024 * 1024)
      throw Error(`Unsafe Windows gallery asset ${name}`);
    return fs.readFileSync(target);
  }
  const manifest = readSafe('manifest.json');
  const sums = readSafe('SHA256SUMS.txt').toString('utf8');
  const gallery = JSON.parse(manifest);
  if (gallery.schema_version !== 1 || gallery.platform !== 'windows' ||
      !Array.isArray(gallery.assets) || !Array.isArray(gallery.captured_languages) ||
      [...gallery.captured_languages].sort().join() !== [...languages].sort().join() ||
      !sums.split(/\r?\n/).includes(`${hash(manifest)}  manifest.json`))
    throw Error('Expected a checksummed ten-language Windows archive');
  const assets = new Map(gallery.assets.map(item => [item.file, item]));
  if (assets.size !== gallery.assets.length) throw Error('Duplicate Windows archive asset');
  function readFile(name, expected) {
    const bytes = readSafe(name);
    const entry = assets.get(name);
    if (entry?.sha256 !== hash(bytes) || entry.bytes !== bytes.length || (expected && expected !== entry.sha256))
      throw Error(`Windows gallery asset digest differs: ${name}`);
    return bytes;
  }
  const byScene = new Map();
  for (const language of languages) {
    const local = JSON.parse(readFile(`${language}/manifest.json`));
    if (local.language !== language || local.dpi !== 144 || local.images.map(i=>i.scene).join() !== scenes.join())
      throw Error(`Windows gallery scene inventory or DPI differs for ${language}`);
    for (const image of local.images) {
      const roles = paired[image.scene] ? ['background','subject'] : ['subject'];
      if (image.windows.map(w=>w.role).join() !== roles.join()) throw Error(`Missing Windows window layers: ${language}/${image.scene}`);
      const build = image.capture_build ?? {source:local.source, product_sha256:local.product_sha256};
      if (!/^[a-f0-9]{64}$/.test(build.product_sha256) || !/^[a-f0-9]{40}$/.test(build.source?.revision))
        throw Error(`Missing Windows capture build identity: ${language}/${image.scene}`);
      for (const layer of image.windows) {
        const expected = `windows/${image.scene}-${layer.role}.png`;
        if (layer.framed !== expected) throw Error('Unexpected Windows layer path');
        const file = `${language}/${expected}`;
        const bytes = readFile(file, layer.framed_sha256);
        const suffix = layer.role === 'background' ? '-back' : '';
        byScene.set(`${language}/${image.scene}${suffix}`, {bytes, build,
          entry:{file, width:layer.w, height:layer.h, layer:layer.role, sha256:layer.framed_sha256}});
      }
    }
  }
  return {byScene, languages, manifest_sha256:hash(manifest), checksums_sha256:hash(sums)};
}

function readRegions(file, gallery) {
  const bytes = fs.readFileSync(file);
  const map = JSON.parse(bytes);
  if (map.schema_version !== 1 || map.source_receipt_sha256 !== gallery.manifest_sha256 ||
      !map.regions || Object.keys(map.regions).sort().join() !== [...gallery.languages].sort().join())
    throw Error('Expected measured Windows regions for this gallery');
  for (const language of gallery.languages) {
    const measured = map.regions[language];
    for (const [scene, count] of Object.entries(textScenes)) {
      const entry = gallery.byScene.get(`${language}/${scene}`).entry;
      const {source_sha256: digest, boxes, suffixes = Array(count).fill('')} = measured[scene] ?? {};
      if (digest !== entry.sha256 || !Array.isArray(boxes) || boxes.length !== count ||
          boxes.some(box => !Array.isArray(box) || box.length !== 4 || !box.every(Number.isInteger)))
        throw Error(`Missing Windows text measurements: ${language}/${scene}`);
      if (!Array.isArray(suffixes) || suffixes.length !== count || suffixes.some(suffix =>
        typeof suffix !== 'string' || suffix.length > 128 || (suffix && (scene === '01-welcome' ||
          suffix.split(/ *\/ */).some(part => !/^[\p{L}\p{N} ._()-]+$/u.test(part) || /^\.+$/.test(part))))))
        throw Error(`Invalid demo path suffix: ${language}/${scene}`);
    }
  }
  return {regions: map.regions, digest: hash(bytes)};
}

async function adaptText(bytes, target, scene, operation, regions) {
  const shortcut = scene === '01-welcome';
  if (!regions || (shortcut && target === 'linux')) return {bytes, changes: []};
  const raw = await sharp(bytes).ensureAlpha().raw().toBuffer({resolveWithObject: true});
  const {width, height} = raw.info;
  const layers = [];
  const changes = [];
  const pathBackground = {'05-dual-pane': [247, 248, 250, 255], '07-extract': [244, 246, 250, 255]};
  for (const [index, box] of regions.boxes.entries()) {
    const boxHeight = box[3];
    const search = scene === '06-search';
    const background = shortcut ? (index ? [255, 255, 255, 255] : [25, 86, 255, 255])
      : pathBackground[scene] ?? (search && index === 0 ? [231, 237, 255, 255] : [255, 255, 255, 255]);
    const base = target === 'macos' ? layout.operation_path_field : targets.linux.operation_demo_path;
    const suffix = regions.suffixes?.[index];
    const label = shortcut ? (index ? '⌘ N' : '⌘ O') : base + (suffix ? '/' + suffix : '');
    layers.push(patchText(raw, box, label, {
      zone: [0, operation ? nativeTitlePixels : px(main.titlebar.height), width, height], background,
      color: shortcut ? (index ? '#626B86' : '#FFFFFF') : search ? '#536489' : '#141827',
      opacity: shortcut ? 0.7 : 1, inset: shortcut ? 4 : 3,
      baseline: boxHeight - (shortcut ? 5 : 7), font: 'Noto Sans, Segoe UI, Arial, sans-serif',
      fontSize: px(shortcut ? 11 : search ? 12 : 13),
    }));
    changes.push({box, label});
  }
  return {bytes: await sharp(bytes).composite(layers).png().toBuffer(), changes};
}

async function titlebar(bytes, width, scene, target, viewer) {
  const height = px(main.titlebar.height);
  const sourceCaption = width - px(controls.length * main.interaction.captionButtonWidth);
  const linux = main.linux_frame;
  const mac = target === 'macos';
  const targetCaption = mac ? width : width - px(linux.captionRightInset + controls.length * linux.captionWidth);
  const rgb = await sharp(bytes).extract({left:Math.floor(width*.62),top:2,width:1,height:1}).removeAlpha().raw().toBuffer();
  const fill = `rgb(${rgb[0]},${rgb[1]},${rgb[2]})`;
  const elements = [];
  async function move(from, span, to) {
    if (from < 0 || to < 0 || span <= 0 || from + span > sourceCaption || to + span > targetCaption)
      throw Error('Windows titlebar content cannot fit the target controls');
    elements.push({input: await sharp(bytes).extract({left:from,top:1,width:span,height:height-2}).png().toBuffer(),left:to,top:1});
  }
  if (viewer) {
    const before = px(main.interaction.statusbarHorizontalInset)-3;
    const after = mac ? px(geo.brandMacX*den)-3 : before + px(linux.outlineWidth);
    await move(before,sourceCaption-before-3,after);
  } else {
    const beforeBrand = px(20*main.density)-3;
    const beforeTabs = px(geo.tabFirstOtherX*den)-3;
    const afterBrand = mac ? px(geo.brandMacX*den)-3 : beforeBrand;
    const afterTabs = mac ? px(geo.tabFirstMacX*den)-3 : beforeTabs;
    const inset = px((geo.settingsRightInset+geo.settingsSize)*den);
    const tabLimit = sourceCaption - inset - 6;
    const count = layout.main_tab_counts[scene] ?? 1;
    const tabSpan = Math.min(tabLimit-beforeTabs,px(count*(geo.tabWidth*den+main.titlebar.tab_gap)+36*main.density)+6);
    await move(beforeBrand,beforeTabs-beforeBrand-3,afterBrand);
    await move(beforeTabs,tabSpan,afterTabs);
    await move(sourceCaption-inset-3,px(geo.settingsSize*den)+6,targetCaption-inset-3);
  }
  const glyph = px(main.interaction.captionIconSize);
  const centers = controls.map((_, i) => targetCaption + px((i+.5)*linux.captionWidth));
  const decorations = mac
    ? ['#FF5F57','#FEBC2E','#28C840'].map((color,i)=>`<circle cx="${24+i*34.5}" cy="${height/2}" r="10.5" fill="${color}"/>`).join('')
    : centers.map(cx=>`<circle cx="${cx}" cy="${height/2}" r="${px(linux.captionSize)/2}" fill="#EDF2FF"/>`).join('');
  if (!mac) for (const [index, control] of controls.entries()) {
    elements.push({input:await sharp(glyphPath(control)).resize(glyph,glyph).png().toBuffer(),
      left:centers[index]-Math.floor(glyph/2),top:Math.floor((height-glyph)/2)});
  }
  const face = svg(width,height,`<rect width="${width}" height="${height}" fill="${fill}"/>${decorations}`+
    `<path d="M0 ${height-.5}H${width}" stroke="${light.border}"/>`);
  return sharp(face).composite(elements).png().toBuffer();
}

async function compose(input, target, language, scene, regions = null) {
  if (!['macos','linux'].includes(target)) throw Error('Unsupported Windows-derived target');
  const {entry,bytes,build} = input;
  const info = await sharp(bytes,{limitInputPixels:12_000_000}).metadata();
  if (info.format !== 'png' || info.width !== entry.width || info.height !== entry.height)
    throw Error(`Windows window geometry differs: ${entry.file}`);
  const operation = entry.layer !== 'background' && (scene === '02-create' || paired[scene] === 'operation');
  const viewer = entry.layer !== 'background' && paired[scene] === 'viewer';
  const adapted = await adaptText(bytes, target, scene, operation, entry.layer === 'background' ? null : regions);
  let png, height = info.height;
  if (operation) {
    const client = await sharp(adapted.bytes).extract({left:0,top:nativeTitlePixels,width:info.width,height:height-nativeTitlePixels}).png().toBuffer();
    const framed = await frameClient(client,target,language,scene);
    png = framed.png; height = framed.height;
  } else {
    const head = await titlebar(bytes,info.width,scene,target,viewer);
    png = await sharp(adapted.bytes).composite([{input:head,top:0,left:0}]).png().toBuffer();
  }
  return {png,width:info.width,height,method:'windows-source-composite',source_platform:'windows',
    target_platform:target,source_scale:scale,source_sha256:entry.sha256,source_build:build,
    titlebar:operation?'synthetic-native-decoration':'synthetic-application-caption',
    ...(adapted.changes.length ? {text_regions: adapted.changes} : {}),
    sha256:hash(png)};
}

module.exports = {readGallery,readRegions,compose};
