/* Refresh the measured foreground titlebars of the image viewer and text editor campaign scenes. */
const fs = require('node:fs');
const path = require('node:path');
const sharp = require('./windows-store-sharp.cjs');
const {patchViewerHeader} = require('./marketing-viewer-frame.cjs');
const {candidateCopy} = require('./build-entry-tools-campaign.cjs');
const artwork = require('./build-windows-store-assets.cjs');
const images = require('./windows-store-image-utils.cjs');
const visual = require('../specs/marketing/windows-store.json');
const campaign = require('../specs/marketing/entry-tools-campaign.json');
const {languages} = require('../resources/ui-languages.json');

const platforms = ['windows', 'linux'];
const scenes = ['03-preview', '04-workspace'];
const canvas = {width: 1920, height: 1080};
const foregroundPosition = {x: 242, y: 101};
const read = path => JSON.parse(fs.readFileSync(path, 'utf8'));

async function assertOutside(before, after, box) {
  const [left, top, right, bottom] = box;
  const options = {limitInputPixels: 12_000_000};
  const [a,b] = await Promise.all([before,after].map(png =>
    sharp(png,options).ensureAlpha().raw().toBuffer({resolveWithObject:true})));
  const {width,height,channels} = a.info;
  if (width !== b.info.width || height !== b.info.height || channels !== b.info.channels ||
      a.data.equals(b.data)) throw Error('Expected a changed titlebar with the original image geometry');
  for (let y = 0; y < height; y++) {
    const start = y * width * channels;
    const ranges = y < top || y >= bottom ? [[0,width]] : [[0,left],[right,width]];
    for (const [x1,x2] of ranges) {
      const offset = start + x1 * channels, end = start + x2 * channels;
      if (!a.data.subarray(offset,end).equals(b.data.subarray(offset,end)))
        throw Error('Image changed outside the foreground titlebar');
    }
  }
}

async function refresh(base, captures, output) {
  const candidate = read(path.join(base, 'manifest.json'));
  const receipt = read(path.join(base, 'scenes.json'));
  if (candidate.status !== 'candidate-marketing' || candidate.source_revision !== receipt.source_revision ||
      receipt.images.length !== languages.length * 3 * 4)
    throw Error('Expected the complete measured campaign export');
  const assets = new Map(candidate.entries.map(e => [e.file,e]));
  const source = new Map(receipt.images.map(e => [e.file,e]));
  const final = path.resolve(output);
  if (fs.existsSync(final)) throw Error('Choose a new output directory');
  fs.mkdirSync(path.dirname(final), {recursive:true});
  const stage = fs.mkdtempSync(path.join(path.dirname(final), '.viewer-refresh-'));
  const entries = [];
  function readAsset(name) {
    const bytes = fs.readFileSync(path.join(base,name));
    if (assets.get(name)?.sha256 !== images.hash(bytes)) throw Error('Original asset checksum differs: ' + name);
    return bytes;
  }
  function save(file, png, fields) {
    const name = path.join(stage,file);
    fs.mkdirSync(path.dirname(name),{recursive:true});
    fs.writeFileSync(name,png,{flag:'wx'});
    entries.push({file,bytes:png.length,sha256:images.hash(png),previous_sha256:assets.get(file).sha256,...fields});
  }
  try {
    for (const [sceneIndex,scene] of scenes.entries()) {
      for (const {id:language} of languages) {
        const capture = path.join(captures[sceneIndex],language,scene+'-viewer');
        const raw = fs.readFileSync(capture+'.png');
        const audit = read(capture+'.json');
        for (const platform of platforms) {
          const prefix = `${platform}/${language}`;
          const original = source.get(`${prefix}/${scene}.png`);
          if (!original?.cocoa_client_sha256?.includes(images.hash(raw))) throw Error('Unexpected viewer source: '+capture);
          const shot = `${prefix}/screenshots/${scene}.png`;
          const promo = `${prefix}/promotional/${scene}-1920x1080.png`;
          const before = readAsset(shot);
          const header = await patchViewerHeader(before,raw,audit,platform,foregroundPosition);
          const expected = sceneIndex === 0 ? 6 : 3;
          if (header.group.commands.length !== expected) throw Error('Selected campaign viewer actions do not match the scene');
          const {left,top,width,height} = header.patch;
          await assertOutside(before,header.png,[left,top,left+width,top+height]);
          const {width:sourceWidth,height:sourceHeight} = await sharp(header.png).metadata();
          const box = images.placement(visual,{cutout_width:sourceWidth,cutout_height:sourceHeight},canvas.width,canvas.height);
          const scaleX = box.imageWidth/sourceWidth, scaleY = box.imageHeight/sourceHeight;
          const config = require(`../specs/marketing/${platform}-store.json`);
          const locale = candidateCopy(config.locales[language],campaign.locales[language]);
          const background = await sharp(Buffer.from(artwork.screenshotPromo(locale,sceneIndex+2,canvas.width,canvas.height)))
            .png().toBuffer();
          const layer = await images.promotionalLayer(header.png,box,platform==='windows'?8:10,visual.screenshot_artwork,canvas);
          const merged = await images.composite(background,layer.png,layer.left,layer.top);
          await images.assertOverlay(merged,layer.png,layer.left,layer.top,background);
          const bleed = 4; // Lanczos sampling around the changed source strip.
          await assertOutside(readAsset(promo),merged,[
            box.imageX+Math.floor(left*scaleX)-bleed, box.imageY+Math.floor(top*scaleY)-bleed,
            box.imageX+Math.ceil((left+width)*scaleX)+bleed, box.imageY+Math.ceil((top+height)*scaleY)+bleed,
          ]);
          save(shot,header.png,{capture_method:original.method,source_viewer_sha256:images.hash(raw),
            source_receipt_sha256:images.hash(fs.readFileSync(path.join(base,'scenes.json'))),patch:header.patch,
            commands:header.group.commands,source_dpr:audit.dpr});
          save(promo,merged,{source_sha256:images.hash(header.png)});
        }
      }
    }
    fs.writeFileSync(path.join(stage,'manifest.json'),JSON.stringify({
      schema_version:1,status:'candidate-viewer-titlebar-refresh',source_revision:receipt.source_revision,entries
    },null,2)+'\n',{flag:'wx'});
    fs.renameSync(stage,final);
  } catch (error) {
    fs.rmSync(stage,{recursive:true,force:true});
    throw error;
  }
  console.log('Refreshed 40 screenshots and 40 promotional images.');
}

if (require.main === module) {
  const [base, viewer, editor, output,...extra] = process.argv.slice(2);
  if (!base || !viewer || !editor || !output || extra.length) {
    console.error('Usage: node scripts/refresh-entry-viewer-marketing.cjs CAMPAIGN_EXPORT IMAGE_CAPTURES TEXT_CAPTURES NEW_OUTPUT');
    process.exitCode = 1;
  } else refresh(base,[viewer,editor],output).catch(error=>{console.error(error.message);process.exitCode=1;});
}
