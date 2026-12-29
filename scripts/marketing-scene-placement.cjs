/* Place real window layers at one common scale and render their individual borders. */
const sharp = require('./windows-store-sharp.cjs');
const images = require('./windows-store-image-utils.cjs');
const {targetFrame} = require('./marketing-platform-composite.cjs');
const frames = require('../specs/marketing/cross-platform-frames.json');
const {main} = require('../specs/visual/layout-scale.json');

function arrange(windows, scene, platform) {
  const hasBackground = windows.length === 2;
  const [back, front] = hasBackground ? windows : [null, windows[0]];
  const operation = ['02-create', '07-extract', '08-check'].includes(scene);
  let x = 0, y = 0;
  if (back) {
    const difference = back.height - front.height;
    x = operation ? Math.round(back.width * .56) : back.width - front.width + 192;
    y = operation ? Math.round(difference * .48) : difference + 144;
    if (operation && Math.abs(difference - y) < 42) y = difference + 52;
  }
  const left = Math.min(x, 0), top = Math.min(y, 0);
  const width = Math.max(back?.width ?? 0, x + front.width) - left;
  const height = Math.max(back?.height ?? 0, y + front.height) - top;
  const target = frames.targets[platform];
  const mainRadius = platform === 'macos' ? frames.source.opaque_main_radius
    : platform === 'linux' ? main.linux_frame.cornerRadius : target.main_radius;
  const operationRadius = platform === 'macos' ? frames.source.opaque_operation_radius : target.operation_radius;
  const windowOutline = platform === 'windows' ? '#B1BBCA' : target?.main_outline ?? '#D4D7DD';
  const operationOutline = platform === 'linux' ? target.operation_outline : windowOutline;
  const layers = [];
  if (back) layers.push({...back, x: -left, y: -top, radius: mainRadius, outline: windowOutline});
  layers.push({...front, x: x-left, y: y-top, radius: operation ? operationRadius : mainRadius,
    outline: operation ? operationOutline : windowOutline});
  return {width, height, layers};
}

async function screenshot(scene) {
  const layers = await Promise.all(scene.layers.map(async layer => ({
    input: await targetFrame(layer.png, layer.radius, layer.outline), left: layer.x, top: layer.y,
  })));
  if (layers.length === 1) return layers[0].input;
  return sharp({create: {width: scene.width, height: scene.height, channels: 4, background: '#00000000'}})
    .composite(layers).png().toBuffer();
}

async function promotion(background, scene, visual, id, canvas) {
  const artwork = id === '02-create'
    ? {...visual.screenshot_artwork, frame: [638, 76, 1206, 910]} : visual.screenshot_artwork;
  const box = images.placement({...visual, screenshot_artwork: artwork},
    {cutout_width: scene.width, cutout_height: scene.height}, canvas.width, canvas.height);
  for (const item of scene.layers) {
    const imageX = box.imageX + Math.round(item.x * box.scale);
    const imageY = box.imageY + Math.round(item.y * box.scale);
    const imageWidth = Math.round(item.width * box.scale), imageHeight = Math.round(item.height * box.scale);
    const resized = await images.screenshotLayer(item.png, {imageWidth, imageHeight});
    const bordered = await targetFrame(resized, item.radius, item.outline, box.scale);
    const layer = await images.promotionalLayer(bordered, {imageX, imageY, imageWidth, imageHeight}, item.radius, artwork, canvas);
    const combined = await images.composite(background, layer.png, layer.left, layer.top);
    await images.assertOverlay(combined, layer.png, layer.left, layer.top, background);
    background = combined;
  }
  return background;
}

module.exports = {arrange, screenshot, promotion};
