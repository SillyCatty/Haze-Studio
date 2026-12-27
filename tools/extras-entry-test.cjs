// Actual Haze Studio index.html / app.js / cuts.js entrypoint using synthetic native bridge.
const assert=require('node:assert/strict');
const path=require('node:path');
const fs=require('node:fs');
const cp=require('node:child_process');
const os=require('node:os');
const {pathToFileURL}=require('node:url');
const {chromium}=require(process.env.HAZE_PLAYWRIGHT||'playwright-core');
(async()=>{
  const temp=fs.mkdtempSync(path.join(os.tmpdir(),'haze-studio-extras-'));
  let browser;
  try {
    const useMotion=Boolean(process.env.HAZE_EXTRAS_SCREENSHOT)&&fs.existsSync('build/studio-motion-study.webm');
    const file=useMotion?path.resolve('build/studio-motion-study.webm'):path.join(temp,'fixture.webm');
    if(!useMotion)cp.execFileSync('ffmpeg',['-hide_banner','-loglevel','error','-y','-f','lavfi','-i','testsrc2=s=320x180:r=15:d=6','-c:v','libvpx','-deadline','realtime','-cpu-used','6',file]);
    browser=await chromium.launch({executablePath:process.env.CHROME_EXE||'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',headless:true,args:['--disable-gpu']});
    const page=await browser.newPage({viewport:useMotion?{width:1600,height:1000}:{width:1370,height:850}});
    const errors=[];page.on('pageerror',e=>errors.push(String(e)));
    const source=pathToFileURL(file).href;
    const thumbnails=useMotion?Array.from({length:10},(_,i)=>'data:image/jpeg;base64,'+cp.execFileSync('ffmpeg',['-hide_banner','-loglevel','error','-ss',String(i*.6),'-i',file,'-frames:v','1','-vf','scale=200:-1','-f','mjpeg','pipe:1']).toString('base64')):[];
    await page.addInitScript(({source,useMotion,thumbnails})=>{
      const style={aspect:'16:9',resolution:1080,fps:60,format:'mp4',background:'#1b2737',backgroundImage:null,margin:.07,radius:28,shadow:true,follow:false,denoise:false,mute:false};
      const fixture={schema:1,title:useMotion?'Motion study':'Synthetic extras fixture',folder:'local-qa',source:'fixture',proxy:source,segments:[],media:{width:useMotion?960:320,height:useMotion?540:180,duration:6,audioTracks:1},trimStart:0,trimEnd:6,speed:1,zooms:[],blurs:[],cuts:[],captions:[],style};
      window.qaCalls=[];
      window.__TAURI__={core:{convertFileSrc:p=>p,invoke:async(n,args)=>{
        qaCalls.push([n,args?JSON.parse(JSON.stringify(args)):null]);
        if(n==='tool_check')return 'ffmpeg QA';
        if(n==='import_video'||n==='open_project')return JSON.parse(JSON.stringify(fixture));
        if(n==='thumbs')return thumbnails;
        if(n==='save_project')return;
        if(n==='analyze_audio')return {duration:6,waveform:Array(192).fill(.25),silences:[{start:1,end:3}],audibleIntervals:[{start:0,end:1},{start:3,end:6}],peakAmplitude:.5,rmsAmplitude:.25,nearFullScaleRatio:0};
        if(n==='import_srt')return [{start:1,end:2,text:'Synthetic imported subtitle'}];
        if(n==='export_srt')return 'synthetic.srt';
        return null;
      }},event:{listen:async()=>()=>{}},window:{getCurrentWindow:()=>({minimize:async()=>{},toggleMaximize:async()=>{},close:async()=>{}})}};
    },{source,useMotion,thumbnails});
    await page.goto(pathToFileURL(path.resolve('ui','index.html')).href);
    // Recording-first launch: explicitly dismiss setup before importing the editor fixture.
    await page.locator('#recordModal').waitFor({state:'visible'});
    await page.locator('#closeModal').click();
    await page.locator('#recordModal').waitFor({state:'hidden'});
    await page.locator('#importVideo').click();
    await page.locator('#projectTitle').filter({hasText:useMotion?'Motion study':'Synthetic extras fixture'}).waitFor();
    await page.waitForFunction(()=>document.getElementById('video').readyState>=1);
    await page.locator('.railbutton[data-tab=audio]').click();
    await page.locator('#extrasAdd').click();
    await page.locator('#extrasCueStart').fill('0.4');
    await page.locator('#extrasCueEnd').fill('0.1');
    await page.locator('#extrasCueText').fill('First subtitle');
    await page.locator('#extrasSaveCue').click();
    assert.match(await page.locator('#extrasCueError').textContent(),/valid start and end/);
    await page.locator('#extrasCueEnd').fill('1.7');
    await page.locator('#extrasSaveCue').click();
    assert.equal(await page.evaluate(()=>project.captions.length),1);
    assert.deepEqual(await page.evaluate(()=>project.captions[0]),{start:.4,end:1.7,text:'First subtitle'});
    await page.locator('#extrasCueList button').first().click();
    await page.locator('#extrasCueText').fill('Edited caption');
    await page.locator('#extrasCueText').press('Control+Enter');
    assert.equal(await page.evaluate(()=>project.captions[0].text),'Edited caption');
    await page.locator('#extrasCueList button').first().click();
    await page.locator('#extrasDuplicateCue').click();
    await page.locator('#extrasCueText').fill('Second caption');
    await page.locator('#extrasSaveCue').click();
    assert.equal(await page.evaluate(()=>project.captions.length),2);
    await page.locator('#extrasCaptionSearch').fill('Second');
    assert.equal(await page.locator('#extrasCueList button').count(),1);
    await page.locator('#extrasCueList button').click();
    await page.locator('#extrasDeleteCue').click();
    assert.equal(await page.evaluate(()=>project.captions.length),1);
    await page.locator('#undo').click();
    assert.equal(await page.evaluate(()=>project.captions.length),2);
    await page.locator('#extrasCaptionSearch').fill('');
    assert.equal(await page.locator('#extrasCueList button').count(),2);
    await page.locator('#extrasExport').click();
    await page.waitForFunction(()=>qaCalls.some(([n])=>n==='export_srt'));
    assert.equal(await page.evaluate(()=>qaCalls.find(([n])=>n==='export_srt')[1].cues.length),2);
    await page.locator('#extrasAnalyze').click();
    await page.locator('#extrasWave').waitFor();
    assert.match(await page.locator('#extrasLevelSummary').textContent(),/Mono sample peak: -6.0 dBFS/);
    await page.locator('#extrasPausePad').fill('0.25');
    await page.locator('#extrasApply').click();
    assert.deepEqual(await page.evaluate(()=>project.cuts),[{start:1.25,end:2.75}]);
    await page.locator('#extrasLength').fill('0.8');
    assert.equal(await page.locator('#extrasApply').isDisabled(),true);
    assert.equal(await page.locator('#extrasWave').isVisible(),false);
    await page.locator('#saveProject').click();
    await page.waitForFunction(()=>qaCalls.some(([n,a])=>n==='save_project'&&a.project.captions.length===2&&a.project.cuts.length===1));
    assert.equal(errors.length,0,errors.join('\n'));
    console.log('Haze Studio entrypoint: manual create/validation/edit/duplicate/search/delete/undo; export & persistence, audio stats & padded cut; stale analysis check passed.');
    if(useMotion){
      await page.evaluate(()=>{project.captions=[{start:0.4,end:2.8,text:'Capture every detail. Make it yours.'},{start:3,end:5.7,text:'A cleaner way to tell your story.'}];window.extrasProjectChanged?.();vid.currentTime=1.6;});
      await page.waitForTimeout(500);
      await page.locator('#extrasCueList button').first().click();
      await page.locator('#extrasCueStart').fill('0.4');
      await page.evaluate(()=>{vid.currentTime=1.6});
      await page.waitForTimeout(400);
      await page.locator('#extrasCaptionEditor').evaluate(el=>el.scrollIntoView({block:'end'}));
      await page.waitForTimeout(300);
      await page.evaluate(()=>document.getElementById('toast')?.classList.add('hidden'));
      await page.screenshot({path:'build/studio-captions-qa.png',animations:'disabled'});
      await page.locator('#extrasCancelCue').click();
      await page.locator('#extrasAnalyze').click();
      await page.locator('#extrasWave').waitFor();
      await page.locator('#extrasAudioSummary').evaluate(el=>el.scrollIntoView({block:'center'}));
      await page.waitForTimeout(400);
      await page.evaluate(()=>document.getElementById('toast')?.classList.add('hidden'));
      await page.screenshot({path:'build/studio-audio-qa.png',animations:'disabled'});
      console.log('Saved synthetic editor screenshots.');
    }
  }finally{if(browser)await browser.close();const scratch=path.join(temp,'fixture.webm');if(fs.existsSync(scratch))fs.unlinkSync(scratch);fs.rmdirSync(temp);}
})().catch(err=>{console.error(err);process.exit(1)});



