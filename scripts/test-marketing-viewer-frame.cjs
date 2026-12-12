/* Targeted test for application controls that used to disappear under the platform frame. */
const assert = require('node:assert/strict');
const sharp = require('./windows-store-sharp.cjs');
const {composeViewerHeader, patchViewerHeader} = require('./marketing-viewer-frame.cjs');
const {light} = require('../specs/visual/tokens.json');

function measurement(text, alignment, measuredWidth, dpr, editor) {
  const width = editor ? 832 : 864;
  const commands = editor ? ['entryExport','entrySave','entryMore']
    : ['', '', 'entryRotateLeft','entryRotateRight','entryExport','entryMore'];
  const first = width - 6 - commands.length * 34;
  const node = (path, properties) => ({path, visible:true, ...properties});
  return {width,height:560,dpr,nodes:[
    node('0',{name:'archiveTitlebar',x:0,y:0,width,height:48}),
    node('0/0',{class:'QQuickRowLayout'}),
    node('0/0/0',{class:'QQuickItem',x:78,y:12,width:79,height:24}),
    node('0/0/1',{class:'QQuickText',x:169,y:16,width:first-169-6-(editor?13:0),height:16,
      text,fontPixelSize:12,contentWidth:measuredWidth,horizontalAlignment:alignment}),
    ...commands.map((name,index)=>node(`0/0/${index+3}`,{class:'ViewerButton',name,x:first+index*34,y:10,width:28,height:28}))
  ]};
}

async function source(audit) {
  const px = n=>Math.round(n*audit.dpr);
  const commands = audit.nodes.filter(n=>n.class==='ViewerButton');
  const icons = commands.map(n=>`<rect x="${px(n.x+10)}" y="${px(20)}" width="${px(8)}" height="${px(8)}" fill="#171a2d"/>`).join('');
  const width=px(audit.width),height=px(audit.height);
  return sharp(Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}">
  <rect width="${width}" height="${height}" fill="${light.canvas}"/>
  <rect x="${px(90)}" y="${px(18)}" width="${px(28)}" height="${px(12)}" fill="#1956ff"/>
  <rect x="${px(170)}" y="${px(18)}" width="${px(20)}" height="${px(10)}" fill="#171a2d"/>${icons}</svg>`))
    .png().toBuffer();
}

(async () => {
  for (const platform of ['windows','linux']) {
    for (const [text,alignment,width,dpr,editor] of [
      ['Dune light.png','AlignLeft',85,2,false],
      ['a-very-long-incident-archive-'.repeat(8)+'2026-Evidence.txt','AlignLeft',760,2,true],
      ['ملف توثيق الحملة والنتائج النهائية '.repeat(8)+'تقرير.pdf','AlignRight',770,1.5,false],
    ]) {
      const audit = measurement(text,alignment,width,dpr,editor);
      const raw = await source(audit);
      const header = await composeViewerHeader(raw,audit,platform);
      assert.equal(header.width,Math.round(audit.width*1.5));
      assert.equal(header.height,72);
      assert.equal(header.textElided,width>100);
      assert.equal(header.group.commands.length,editor?3:6);
      assert.ok(header.title.right<header.group.left && header.group.right<header.divider &&
        header.divider<header.captionLeft,platform);
      const {data,info}=await sharp(header.png).raw().toBuffer({resolveWithObject:true});
      for (const action of header.group.commands) {
        const x=Math.round((action.left+action.width/2)*1.5/dpr), y=36;
        assert.ok(data[(y*info.width+x)*info.channels]<80,'command glyph must remain visible');
      }
      const base=await sharp({create:{width:1600,height:1020,channels:4,background:'#55667799'}}).png().toBuffer();
      const patched=await patchViewerHeader(base,raw,audit,platform,{x:242,y:101});
      const compare = async bytes=>sharp(bytes).extract({left:0,top:180,width:1600,height:100}).raw().toBuffer();
      assert.deepEqual(await compare(patched.png),await compare(base),'viewer body is unchanged');
      await assert.rejects(patchViewerHeader(base,raw,audit,platform,{x:500,y:0}),/outside/);
    }
  }
  console.log('Viewer frame checks passed for both platforms, long names, RTL and DPR 1.5/2.');
})().catch(error=>{console.error(error);process.exitCode=1;});
