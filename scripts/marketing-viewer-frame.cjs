/* Reframe a measured Cocoa viewer header for the Windows and Linux campaign composites. */
const path = require('node:path');
const sharp = require('./windows-store-sharp.cjs');
const {main} = require('../specs/visual/layout-scale.json');
const {light} = require('../specs/visual/tokens.json');
const {targets} = require('../specs/marketing/cross-platform-frames.json');
const scale = require('../specs/capture/marketing-screenshot-scale.json').physical_pixels_per_qt_logical_pixel;
const glyphs = ['minimize', 'maximize', 'close'];
const svg = (width, height, marks) => Buffer.from(
  `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}">${marks}</svg>`);
const escape = value => value.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

function headerNodes(audit) {
  const bar = audit.nodes.find(n => n.visible && n.name === 'archiveTitlebar');
  if (!bar) throw Error('Viewer titlebar measurement is missing');
  const row = audit.nodes.find(n => n.visible && n.class === 'QQuickRowLayout' &&
    n.path.startsWith(bar.path + '/') && !n.path.slice(bar.path.length + 1).includes('/'));
  const children = row ? audit.nodes.filter(n => n.visible && n.path.startsWith(row.path + '/') &&
    !n.path.slice(row.path.length + 1).includes('/')) : [];
  const brand = children.find(n => n.class === 'QQuickItem');
  const title = children.find(n => n.class === 'QQuickText' && typeof n.text === 'string');
  const commands = children.filter(n => /^ViewerButton(?:$|_)/.test(n.class)).sort((a, b) => a.x - b.x);
  if (!brand || !title || !commands.some(n => n.name === 'entryExport') ||
      commands.at(-1)?.name !== 'entryMore') throw Error('Incomplete viewer titlebar measurement');
  return {bar, brand, title, commands};
}

async function elidedTitle(title, available, dpr) {
  const cells = [...new Intl.Segmenter(undefined, {granularity: 'grapheme'}).segment(title.text)]
    .map(({segment}) => segment);
  const render = text => sharp({text: {
    text: `<span foreground="${light.text}">${escape(text)}</span>`,
    font: `sans-serif Semi-Bold ${title.fontPixelSize}`, dpi: Math.round(72 * dpr), rgba: true,
  }}).png().toBuffer({resolveWithObject: true});
  let best = await render('…');
  if (best.info.width > available) throw Error('Viewer filename has no room for an ellipsis');
  let low = 1, high = cells.length;
  while (low <= high) {
    const kept = Math.floor((low + high) / 2);
    const start = Math.ceil(kept / 2), end = Math.floor(kept / 2);
    const value = kept === cells.length ? title.text
      : cells.slice(0, start).join('') + '…' + (end ? cells.slice(-end).join('') : '');
    const test = await render(value);
    if (test.info.width <= available) {
      best = test;
      low = kept + 1;
    } else high = kept - 1;
  }
  return best;
}

async function composeViewerHeader(png, audit, platform) {
  if (!['windows', 'linux'].includes(platform)) throw Error('Unsupported viewer frame target');
  const {dpr, width} = audit;
  const px = n => Math.round(n * dpr);
  const {bar, brand, title, commands} = headerNodes(audit);
  const outerWidth = px(width), barHeight = px(bar.height);
  const input = await sharp(png, {limitInputPixels: 12_000_000}).metadata();
  if (dpr < scale || dpr > 4 || input.format !== 'png' || input.width !== outerWidth ||
      input.height !== px(audit.height) || bar.x !== 0 || bar.y !== 0 || bar.width !== width ||
      bar.height !== main.titlebar.height)
    throw Error('Viewer source geometry differs from the measured Cocoa client');

  const isLinux = platform === 'linux';
  const {interaction, linux_frame: linux} = main;
  const gap = interaction.toolbarContentGap;
  const frameInset = isLinux ? linux.outlineWidth : 0;
  const captionWidth = isLinux ? linux.captionWidth : interaction.captionButtonWidth;
  const captionLeft = width - frameInset - (isLinux ? linux.captionRightInset : 0) - glyphs.length * captionWidth;
  const divider = captionLeft - gap - 1;
  const groupEnd = commands.at(-1).x + commands.at(-1).width;
  // The shared layout places the unsaved indicator between the filename and the first command.
  const groupStart = Math.min(commands[0].x, title.x + title.width + gap);
  const groupRight = px(divider - 2 * gap), groupWidth = px(groupEnd) - px(groupStart);
  const groupLeft = groupRight - groupWidth;
  const brandLeft = px(frameInset + interaction.statusbarHorizontalInset);
  const titleLeft = brandLeft + px(title.x - brand.x);
  const titleRight = groupLeft - px(gap);
  if (groupWidth <= 0 || groupEnd > width || titleRight <= titleLeft ||
      px(brand.x + brand.width) > px(title.x) || title.x + title.width > groupStart)
    throw Error('Viewer controls or filename overlap at the target geometry');

  const copy = async (left, top, width, height, destinationX, destinationY) => ({
    input: await sharp(png).extract({left, top, width, height}).png().toBuffer(),
    left: destinationX, top: destinationY,
  });
  const wordmark = await copy(px(brand.x), px(brand.y), px(brand.x + brand.width) - px(brand.x),
    px(brand.height), brandLeft, px(brand.y));
  const group = await copy(px(groupStart), 0, groupWidth, barHeight, groupLeft, 0);

  const available = titleRight - titleLeft;
  const rightAligned = title.horizontalAlignment === 'AlignRight';
  const filenameWidth = Math.min(px(title.width), Math.ceil(title.contentWidth * dpr) + 2);
  let filename, textElided = false;
  if (filenameWidth > 0 && filenameWidth <= available) {
    const sourceX = px(title.x) + (rightAligned ? px(title.width) - filenameWidth : 0);
    filename = await copy(sourceX, px(title.y), filenameWidth, px(title.height),
      rightAligned ? titleRight - filenameWidth : titleLeft, px(title.y));
  } else {
    const rendered = await elidedTitle(title, available, dpr);
    filename = {input: rendered.data, left: rightAligned ? titleRight - rendered.info.width : titleLeft,
      top: Math.round((barHeight - rendered.info.height) / 2)};
    textElided = true;
  }

  const iconSize = px(interaction.captionIconSize);
  const midY = px(bar.height / 2);
  const centers = glyphs.map((_, index) => px(captionLeft + (index + 0.5) * captionWidth));
  const linuxFill = '#EDF2FF';
  const circles = isLinux ? centers.map(cx =>
    `<circle cx="${cx}" cy="${midY}" r="${px(linux.captionSize) / 2}" fill="${linuxFill}"/>`).join('') : '';
  const line = `<rect x="${px(divider)}" y="${midY - iconSize / 2}" width="${px(1)}" height="${iconSize}" fill="${light.border}"/>`;
  const face = svg(outerWidth, barHeight,
    `<rect width="${outerWidth}" height="${barHeight}" fill="${light.canvas}"/>${line}${circles}`);
  const icons = await Promise.all(glyphs.map(async (name, index) => ({
    input: await sharp(path.join(__dirname, '..', 'design/assets/png/light', name + '@2x.png'))
      .resize(iconSize, iconSize).png().toBuffer(),
    left: centers[index] - Math.floor(iconSize / 2), top: midY - Math.floor(iconSize / 2),
  })));
  const widthAtScale = Math.round(width * scale), heightAtScale = Math.round(bar.height * scale);
  const sourceHeader = await sharp(face).composite([wordmark, filename, group, ...icons]).png().toBuffer();
  const header = await sharp(sourceHeader).resize(widthAtScale, heightAtScale).png().toBuffer();
  return {png: header, width: widthAtScale, height: heightAtScale, textElided,
    group: {left: groupLeft, right: groupRight, sourceLeft: px(groupStart), width: groupWidth, dpr,
      commands: commands.map(n => ({name: n.name, left: px(n.x) - px(groupStart) + groupLeft, width: px(n.width)}))},
    divider: px(divider), captionLeft: px(captionLeft), title: {left: titleLeft, right: titleRight}};
}

async function patchViewerHeader(scene, capture, audit, platform, position) {
  const header = await composeViewerHeader(capture, audit, platform);
  const {x, y} = position;
  const original = await sharp(scene).metadata();
  const inset = Math.ceil((platform === 'linux' ? main.linux_frame.cornerRadius : targets.windows.main_radius) * scale);
  const height = header.height - Math.ceil(scale);
  const span = header.width - inset * 2;
  if (!Number.isInteger(x) || !Number.isInteger(y) || x < 0 || y < 0 ||
      x + header.width > original.width || y + header.height > original.height)
    throw Error('Measured foreground viewer is outside the campaign screenshot');
  // Preserve the existing outer radius and bottom join of the composited header.
  const strip = await sharp(header.png).extract({left: inset, top: 0, width: span, height})
    .ensureAlpha().raw().toBuffer();
  const {data, info} = await sharp(scene).ensureAlpha().raw().toBuffer({resolveWithObject: true});
  const rowBytes = span * info.channels;
  for (let row = 0; row < height; row++) {
    const target = ((y + row) * info.width + x + inset) * info.channels;
    strip.copy(data, target, row * rowBytes, (row + 1) * rowBytes);
  }
  const png = await sharp(data, {raw: info}).png().toBuffer();
  return {...header, png, patch: {left: x + inset, top: y, width: span, height}};
}

module.exports = {composeViewerHeader, patchViewerHeader};
