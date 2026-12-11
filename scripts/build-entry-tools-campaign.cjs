/* Export candidate campaign copy and artwork without changing the released listings. */
const fs = require('node:fs');
const path = require('node:path');
const artwork = require('./build-windows-store-assets.cjs');
const campaign = require('../specs/marketing/entry-tools-campaign.json');
const visual = require('../specs/marketing/windows-store.json');

const scenes = ['01-welcome', '02-create', '03-preview', '04-workspace'];
const fieldForScene = [null, 'create', 'image', 'text'];
const platforms = ['macos', 'windows', 'linux'];
const canvas = {width: 1920, height: 1080};

function candidateCopy(locale, draft) {
  const promotions = locale.promotions.map((item, index) =>
    index === 0 ? {...item, body: draft.welcome_body} : {...item, ...draft[fieldForScene[index]]});
  return {...locale, promotions};
}

async function build(input, output) {
  const sharp = require('./windows-store-sharp.cjs');
  const images = require('./windows-store-image-utils.cjs');
  const captureDir = fs.realpathSync(input);
  const outputDir = path.resolve(output);
  const receipt = JSON.parse(fs.readFileSync(path.join(captureDir, 'scenes.json'), 'utf8'));
  if (receipt.schema_version !== 1 || !/^[0-9a-f]{40}$/.test(receipt.source_revision))
    throw Error('Candidate capture receipt must identify a full source revision');
  if (fs.existsSync(outputDir)) throw Error('Choose a new output directory');
  const languages = Object.keys(visual.locales);
  if (campaign.schema_version !== 1 || Object.keys(campaign.locales).sort().join() !== [...languages].sort().join())
    throw Error('Candidate copy must include each product language');
  if (!Array.isArray(receipt.images) || receipt.images.length !== platforms.length * languages.length * scenes.length)
    throw Error('Candidate captures must cover all platforms, languages and scenes');

  const outputParent = path.dirname(outputDir);
  fs.mkdirSync(outputParent, {recursive: true});
  const stage = fs.mkdtempSync(path.join(outputParent, '.entry-tools-'));
  const entries = [];
  function save(file, bytes, detail = {}) {
    const destination = path.join(stage, file);
    fs.mkdirSync(path.dirname(destination), {recursive: true});
    fs.writeFileSync(destination, bytes, {flag: 'wx'});
    entries.push({file, bytes: Buffer.byteLength(bytes), sha256: images.hash(bytes), ...detail});
  }

  try {
    save('linux/snap-store/summary.txt', campaign.snap_listing.summary + '\n');
    save('linux/snap-store/description.txt',
      campaign.snap_listing.introduction + '\n\n' + campaign.locales['en-US'].listing + '\n');
    const lookup = new Map(receipt.images.map(item => [item.file, item]));
    for (const platform of platforms) {
      const config = require(`../specs/marketing/${platform}-store.json`);
      for (const language of languages) {
        const prefix = `${platform}/${language}`;
        const draft = campaign.locales[language];
        const locale = candidateCopy(config.locales[language], draft);
        save(`${prefix}/text/listing-addition.txt`, draft.listing + '\n');
        for (const [index, scene] of scenes.entries()) {
          const relative = `${prefix}/${scene}.png`;
          const capture = lookup.get(relative);
          if (!capture || !['macos-cocoa-composite', 'platform-composite', 'native-window'].includes(capture.method))
            throw Error(`Unattributed candidate image: ${relative}`);
          const source = fs.readFileSync(path.join(captureDir, relative));
          if (images.hash(source) !== capture.sha256) throw Error(`Capture digest differs: ${relative}`);
          const {width, height, format} = await sharp(source, {limitInputPixels: 12_000_000}).metadata();
          if (format !== 'png' || width < 400 || height < 300)
            throw Error(`Invalid candidate capture geometry: ${relative}`);
          const background = await sharp(Buffer.from(artwork.screenshotPromo(locale, index, canvas.width, canvas.height)))
            .png().toBuffer();
          const layout = index === 1
            ? {...visual, screenshot_artwork: {...visual.screenshot_artwork, frame: [638, 76, 1206, 910]}}
            : visual;
          const box = images.placement(layout, {cutout_width: width, cutout_height: height}, canvas.width, canvas.height);
          const radius = {macos: 16, windows: 8, linux: 10}[platform];
          const layer = await images.promotionalLayer(source, box, radius, layout.screenshot_artwork, canvas);
          const promo = await images.composite(background, layer.png, layer.left, layer.top);
          await images.assertOverlay(promo, layer.png, layer.left, layer.top, background);
          save(`${prefix}/screenshots/${scene}.png`, source, {capture_method: capture.method});
          save(`${prefix}/promotional/${scene}-1920x1080.png`, promo,
            {source_sha256: capture.sha256, capture_method: capture.method});
          save(`${prefix}/text/${scene}.txt`, locale.promotions[index].caption + '\n');
        }
      }
    }
    save('scenes.json', JSON.stringify(receipt, null, 2) + '\n');
    fs.writeFileSync(path.join(stage, 'manifest.json'), JSON.stringify({
      schema_version: 1, status: 'candidate-marketing', source_revision: receipt.source_revision, entries
    }, null, 2) + '\n', {flag: 'wx'});
    fs.renameSync(stage, outputDir);
  } catch (error) {
    fs.rmSync(stage, {recursive: true, force: true});
    throw error;
  }
}

if (require.main === module) {
  const [input, output, ...extra] = process.argv.slice(2);
  if (!input || !output || extra.length) {
    console.error('Usage: node scripts/build-entry-tools-campaign.cjs SCENE_DIRECTORY NEW_OUTPUT_DIRECTORY');
    process.exitCode = 1;
  } else {
    build(input, output).catch(error => {
      console.error(error.message);
      process.exitCode = 1;
    });
  }
}

module.exports = {candidateCopy};
