// Isolated browser QA for audio/caption inspector with synthetic native responses.
const assert = require('node:assert/strict');
const path = require('node:path');
const {chromium}=require(process.env.HAZE_PLAYWRIGHT||'playwright-core');
(async()=>{
  const browser=await chromium.launch({
    executablePath:process.env.CHROME_EXE||'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    headless:true,args:['--disable-gpu']
  });
  try {
    const page=await browser.newPage();
    const errors=[];
    page.on('pageerror',err=>errors.push(String(err)));
    await page.setContent('<section data-pane="audio"></section><div id="stage" style="position:relative;width:640px;height:360px"><video id="video"></video></div>');
    await page.addStyleTag({path:path.resolve('ui/extras.css')});
    await page.addScriptTag({path:path.resolve('ui/extras.js')});
    await page.evaluate(()=>{
      window.fixture={folder:'mock',source:'mock.mp4',media:{duration:6,audioTracks:2},trimStart:0,trimEnd:6,speed:1,captions:[]};
      window.calls=[];window.applied=[];window.notices=[];
      let t=0;
      const video=document.getElementById('video');
      Object.defineProperty(video,'currentTime',{configurable:true,get(){return t},set(x){t=x;video.dispatchEvent(new Event('timeupdate'));}});
      window.inspector=HazeExtras.init({
        getProject:()=>fixture,video,toast:m=>notices.push(m),
        applySilences:intervals=>applied.push(...intervals),
        setCaptions:cues=>fixture.captions=cues,
        invoke:async(name,args)=>{
          calls.push({name,args});
          if(name==='analyze_audio')return {
            duration:6, waveform:Array.from({length:192},(_,i)=>i>=32&&i<64?0:.4),
            silences:[{start:1,end:2}],audibleIntervals:[{start:0,end:1},{start:2,end:6}]
          };
          if(name==='import_srt')return [{start:1,end:3,text:'<img src=x onerror=alert(1)>\\nSynthetic subtitle'}];
          if(name==='export_srt')return 'mock.srt';
          throw new Error('Unexpected native call');
        }
      });
    });
    const panel=page.locator('#hazeExtras');
    await panel.waitFor();
    assert.equal(await page.locator('#extrasTrack option').count(),2);
    assert.equal(await page.locator('#extrasApply').isDisabled(),true);
    await page.locator('#extrasTrack').selectOption('1');
    await page.locator('#extrasAnalyze').click();
    await page.locator('#extrasWave').waitFor();
    assert.equal(await page.locator('#extrasAudioSummary').textContent(),'1 quiet segment · 0:01.0 quiet');
    assert.equal(await page.evaluate(()=>calls[0].args.options.trackIndex),1);
    await page.locator('#extrasApply').click();
    assert.deepEqual(await page.evaluate(()=>applied),[{start:1,end:2}]);
    await page.locator('#extrasIntervals button').click();
    assert.equal(await page.locator('#video').evaluate(v=>v.currentTime),1);
    await page.locator('#extrasImport').click();
    const overlay=page.locator('.extras-caption-overlay');
    await overlay.waitFor();
    assert.match(await overlay.textContent(),/<img src=/);
    assert.equal(await overlay.locator('img').count(),0);
    await page.locator('#extrasVisible').uncheck();
    assert.equal(await overlay.isVisible(),false);
    await page.locator('#extrasVisible').check();
    assert.equal(await overlay.isVisible(),true);
    await page.locator('#extrasExport').click();
    assert.equal(await page.evaluate(()=>calls.at(-1).name),'export_srt');
    await page.locator('#extrasClear').click();
    assert.equal(await overlay.isVisible(),false);
    assert.equal(await page.locator('#extrasExport').isDisabled(),true);
    await page.evaluate(()=>{fixture={...fixture,folder:'next',source:'next.mp4',media:{duration:6,audioTracks:0}};inspector.projectChanged();});
    assert.equal(await page.locator('#extrasWave').isVisible(),false);
    assert.equal(await page.locator('#extrasAnalyze').isDisabled(),true);
    assert.equal(errors.length,0,errors.join('\n'));
    console.log('Audio and captions inspector: 16 checks passed.');
  }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exit(1)});

