/* Check language coverage and locale-specific typography without desktop or native images. */
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const artwork = require('./build-windows-store-assets.cjs');
const {candidateCopy} = require('./build-entry-tools-campaign.cjs');
const campaign = require('../specs/marketing/entry-tools-campaign.json');
const languages = require('../resources/ui-languages.json').languages.map(item => item.id).sort();
const scenes = ['01-welcome', '02-create', '03-preview', '04-workspace'];
const {publication_scenes: eightScenes} = require('../specs/marketing/windows-store.json');
const {locales: eightCopy, paired_scenes: paired} = require('../specs/marketing/eight-scene-artwork.json');
const simplifiedChineseTemplateLocales = ['zh-TW', 'ja-JP', 'ko-KR'];
assert.deepEqual(Object.keys(campaign.locales).sort(), languages);
assert.ok(campaign.snap_listing.summary.length <= 79);
assert.ok(campaign.snap_listing.introduction);
for (const platform of ['windows', 'macos', 'linux']) {
  const config = require(`../specs/marketing/${platform}-store.json`);
  assert.deepEqual(Object.keys(config.locales).sort(), languages);
  for (const [language, copy] of Object.entries(config.locales)) {
    assert.equal(copy.features.length, 10, language);
    assert.ok(copy.description && copy.short_description && copy.font_family, language);
    if (platform === 'windows' && !['en-US', 'zh-CN'].includes(language)) {
      assert.ok(copy.review_notes?.runFullTrust && copy.review_notes?.certification, `${language} review notes`);
    }
    assert.deepEqual(copy.promotions.map(item => item.id), scenes);
    const readme = language === 'en-US' ? 'README.md' : `README.${language}.md`;
    const tagline = /<p align="center"><strong>(.*?)<\/strong><\/p>/.exec(fs.readFileSync(path.join(__dirname, '..', readme), 'utf8'))?.[1];
    const expected = language === 'zh-CN' ? '压缩和解压，都简单一点。' : tagline.replace(/[。.]?$/u, language === 'zh-TW' || language === 'ja-JP' ? '。' : '.');
    assert.ok(expected, `${language} product tagline`);
    assert.equal(copy.promotions[0].headline.join('').replace(/\s/gu, ''), expected.replace(/\s/gu, ''), `${platform} ${language} welcome tagline`);

    assert.ok(copy.promotions[0].screenshot_eyebrow, `${platform} ${language} welcome screenshot eyebrow`);
    assert.equal(copy.promotions[0].eyebrow, 'XDZIP', `${platform} ${language} feature illustration eyebrow`);
    const draft = campaign.locales[language];
    assert.ok(draft.listing, language);
    const candidate = candidateCopy(copy, draft);
    assert.deepEqual(candidate.promotions.map(item => item.id), scenes);
    assert.equal(candidate.promotions[0].screenshot_eyebrow, copy.promotions[0].screenshot_eyebrow);
    if (language === 'zh-CN' || language === 'zh-TW') {
      assert.doesNotMatch(JSON.stringify(draft), /包[內内]/u);
    }
    for (let index = 0; index < scenes.length; index++) {
      assert.ok(copy.promotions[index].headline.at(-1).endsWith(['zh-CN','zh-TW','ja-JP'].includes(language) ? '。' : '.'), `${platform} ${language} punctuation`);
      assert.ok(copy.screenshot_captions[scenes[index]], language);
      const svg = artwork.screenshotPromo(copy, index, 1920, 1080);
      assert.ok(!svg.includes('capture-shadow'), 'The base must exclude the screenshot silhouette');
      const wordmark = fs.readFileSync(path.join(__dirname, '..', 'design/assets/brand/wordmark-light.svg')).toString('base64');
      assert.ok(svg.includes(wordmark), `${platform} ${language} ${scenes[index]} brand wordmark`);
      assert.ok(svg.includes(index === 0 ? copy.promotions[0].screenshot_eyebrow : copy.promotions[index].eyebrow), `${platform} ${language} ${scenes[index]} screenshot eyebrow`);
      assert.ok(svg.includes(`font-family="${copy.font_family}"`), `${platform} ${language} font`);
      assert.ok(!svg.includes('undefined'), `${platform} ${language} missing artwork text`);
      const item = candidate.promotions[index];
      assert.ok(item.eyebrow && item.headline.length && item.body.length &&
        item.caption.length <= 200, `${language} candidate ${scenes[index]}`);
      const candidateSvg = artwork.screenshotPromo(candidate, index, 1920, 1080);
      assert.ok(candidateSvg.includes(wordmark) && !candidateSvg.includes('undefined'));
      if (index > 0 && simplifiedChineseTemplateLocales.includes(language)) {
        const context = `${platform} ${language} ${scenes[index]}`;
        const template = config.locales['zh-CN'].promotions[index];
        const promotion = copy.promotions[index];
        assert.equal(promotion.headline.length, template.headline.length, `${context} headline lines`);
        assert.equal(promotion.body.length, template.body.length, `${context} body lines`);
        const renderedBody = [...svg.matchAll(/<text x="78" y="(\d+)"/g)]
          .filter(([, y]) => Number(y) > 235);
        assert.equal(renderedBody.length, template.body.length, `${context} rendered body lines`);
      }
    }
  }
}
assert.deepEqual(Object.keys(eightCopy).sort(), languages);
assert.deepEqual(Object.keys(paired), ['03-preview','04-workspace','07-extract','08-check']);
for (const [language, copy] of Object.entries(eightCopy)) {
  assert.deepEqual(copy.promotions.map(item => item.id), eightScenes);
  assert.deepEqual(Object.keys(copy.screenshot_captions), eightScenes);
  if (['zh-CN', 'zh-TW'].includes(language)) assert.doesNotMatch(JSON.stringify(copy), /(?<!打)包[內内]/u);
  for (const [index, item] of copy.promotions.entries()) {
    assert.ok(item.eyebrow && item.headline.length && item.headline.length <= 3 && item.body.length);
    assert.ok(item.caption && item.caption.length <= 200);
    assert.equal(item.caption, copy.screenshot_captions[item.id]);
    const font_family = require('../specs/marketing/windows-store.json').locales[language].font_family;
    const svg = artwork.screenshotPromo({...copy, font_family, uniform_headline: true}, index, 1920, 1080);
    const sizes = [...svg.matchAll(/<text x="74" y="\d+" font-family="[^"]+" font-size="([\d.]+)"/g)].map(([, size]) => size);
    assert.equal(sizes.length, item.headline.length);
    assert.equal(new Set(sizes).size, 1);
    assert.ok(Number(sizes[0]) >= 40, `${language} ${item.id} headline is too small`);
    assert.doesNotMatch(svg, /<text x="78" y="(?:7[6-9]\d|[89]\d\d)"/, `${language} ${item.id} body reaches the logo`);
  }
}
console.log('Ten-language copy, scenes and locale-specific font selection passed.');
