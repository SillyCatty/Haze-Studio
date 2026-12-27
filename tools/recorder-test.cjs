'use strict';
// Mock native bridge: no capture process, display, microphone or audio device.
// Exercises the user-facing recorder state machine, including first launch.
const assert=require('node:assert/strict'),path=require('node:path'),fs=require('node:fs'),cp=require('node:child_process');
const {pathToFileURL}=require('node:url');
const {chromium}=require(process.env.HAZE_PLAYWRIGHT||'playwright-core');
fs.mkdirSync('build',{recursive:true});
if(!fs.existsSync('build/qa-fixture.webm'))cp.execFileSync('ffmpeg',['-hide_banner','-loglevel','error','-y','-f','lavfi','-i','testsrc2=s=640x360:r=30:d=5','-c:v','libvpx','-deadline','realtime','-cpu-used','6','build/qa-fixture.webm']);
const proxy=pathToFileURL(path.resolve('build','qa-fixture.webm')).href;
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.CHROME_EXE||'C:/Program Files/Google/Chrome/Application/chrome.exe',headless:true,args:['--disable-gpu']});
 try{
  const page=await browser.newPage({viewport:{width:1370,height:850}});
  const errors=[];page.on('pageerror',e=>errors.push(String(e)));
  await page.addInitScript(({proxy})=>{
   const style={aspect:'16:9',resolution:1080,fps:30,format:'mp4',background:'#1b2737',backgroundImage:null,margin:.07,radius:28,shadow:true,follow:false,denoise:false,mute:false};
   const project={schema:1,title:'Mock recorded project',folder:'local-qa',source:'fixture',proxy,segments:[],media:{width:640,height:360,duration:5,audioTracks:2},trimStart:0,trimEnd:5,speed:1,zooms:[],blurs:[],cuts:[],captions:[],style};
   const request=[];window.qa={request,missing:false,nextStartError:false,forceFail:false};let state=null;
   const sources=[{id:101,kind:'monitor',name:'Synthetic Display',x:0,y:0,width:1920,height:1080,processId:0},{id:333,kind:'window',name:'Synthetic QA window',x:0,y:0,width:640,height:360,processId:444}];
   window.__TAURI__={core:{convertFileSrc:p=>p,invoke:async(n,args)=>{
    request.push({n,args});
    if(n==='tool_check')return 'ffmpeg QA';
    if(n==='capture_capabilities')return window.qa.missing?{available:false,error:'Install FFmpeg with gfxcapture and FFprobe on PATH.',encoders:[],audioDevices:[]}:{available:true,encoders:['libx264','h264_nvenc'],audioDevices:[{id:'fake-mic',name:'Synthetic microphone'},{id:'fake-loopback',name:'Synthetic loopback'}],error:null,audioError:null};
    if(n==='list_sources')return sources;
    if(n==='test_capture_encoder')return;
    if(n==='start_recording'){
     if(args.options.consent!==true)throw 'Missing consent';
     if(window.qa.nextStartError){window.qa.nextStartError=false;throw 'Synthetic start failure'}
     state={active:true,paused:false,seconds:1,sourceName:'Synthetic QA window',zoomCount:1,failed:false,error:null};return;
    }
    if(n==='recording_status')return state?window.qa.forceFail?{...state,active:false,failed:true,error:'Synthetic capture ended'}:state:null;
    if(n==='pause_recording'){state={...state,active:false,paused:true};return}
    if(n==='resume_recording'){state={...state,active:true,paused:false,seconds:2};return}
    if(n==='stop_recording'){state=null;return JSON.parse(JSON.stringify(project))}
    if(n==='cancel_recording'){state=null;return 'Synthetic retained files'}
    if(n==='thumbs'||n==='analyze_audio')return [];
    return null;
   }},event:{listen:async()=>()=>{}},window:{getCurrentWindow:()=>({minimize:async()=>{},toggleMaximize:async()=>{},close:async()=>{}})}};
  },{proxy});
  await page.goto(pathToFileURL(path.resolve('ui','index.html')).href);
  const modal=page.locator('#recordModal'),start=page.locator('#startRecord'),pill=page.locator('#recordPill');
  const req=()=>page.evaluate(()=>window.qa.request);
  const count=async n=>(await req()).filter(x=>x.n===n).length;
  async function select(id,label){await page.locator('#'+id+' + .select-trigger').click();await page.getByRole('option',{name:label,exact:true}).click();}
  async function setup(){
   await modal.waitFor({state:'visible'});await page.locator('#captureHint').filter({hasText:'source(s) available'}).waitFor();
   assert.ok(await start.isDisabled(),'start is disabled before explicit source and consent');
   await select('sourcePicker','Synthetic QA window (640 x 360)');
   assert.ok(await start.isDisabled(),'selected source alone is not consent');
   await select('captureFps','30 FPS');await select('captureResolution','Up to 720p');
  }
  async function begin(){
   await page.locator('#consent').check();await start.click();await pill.waitFor({state:'visible',timeout:8500});
   await page.locator('#recordLabel').filter({hasText:'Recording'}).waitFor();
  }
  await setup();
  assert.equal(await count('start_recording'),0,'initial launch never records');
  await page.locator('#testEncoder').click();await page.locator('#captureHint').filter({hasText:'Encoder test passed'}).waitFor();
  await select('mic','Synthetic microphone');await select('systemAudio','Synthetic microphone');
  await page.locator('#consent').check();assert.ok(await start.isDisabled(),'duplicate device prohibited');
  await select('systemAudio','Synthetic loopback');assert.ok(await start.isDisabled(),'new configuration resets consent');
  await page.locator('#consent').check();await start.click();await start.filter({hasText:'Starting in'}).waitFor();
  await page.locator('#recordSkip').click();await modal.waitFor({state:'hidden'});await page.waitForTimeout(3300);
  assert.equal(await count('start_recording'),0,'cancelled countdown never calls native start');
  await page.locator('#newRecord').click();await setup();
  await select('mic','Synthetic microphone');await select('systemAudio','Synthetic loopback');await page.locator('#autoZoom').check();await begin();
  const options=(await req()).filter(x=>x.n==='start_recording').at(-1).args.options;
  assert.deepEqual(options,{id:333,kind:'window',sourceName:'Synthetic QA window',processId:444,fps:30,resolution:720,encoder:'libx264',mic:'fake-mic',systemAudio:'fake-loopback',autoZoom:true,consent:true});
  await page.locator('#pauseRecord').click();await page.locator('#recordLabel').filter({hasText:'Paused'}).waitFor();
  assert.equal(await count('pause_recording'),1);
  await page.locator('#pauseRecord').click();await page.locator('#recordLabel').filter({hasText:'Recording'}).waitFor();
  assert.equal(await count('resume_recording'),1);
  await page.locator('#stopRecord').click();await pill.waitFor({state:'hidden'});
  await page.locator('#projectTitle').filter({hasText:'Mock recorded project'}).waitFor();
  assert.equal(await count('stop_recording'),1);
  await page.locator('#newRecord').click();await setup();await begin();
  await page.locator('#cancelRecord').click();await pill.waitFor({state:'hidden'});assert.equal(await count('cancel_recording'),1);
  await page.locator('#newRecord').click();await setup();await page.evaluate(()=>window.qa.nextStartError=true);
  await page.locator('#consent').check();await start.click();await page.locator('#captureHint').filter({hasText:'Synthetic start failure'}).waitFor({timeout:8000});
  assert.ok(await pill.isHidden());assert.ok(await start.isDisabled());
  await page.locator('#captureRefresh').click();await setup();await begin();
  await page.evaluate(()=>window.qa.forceFail=true);await page.locator('#recordLabel').filter({hasText:'Capture ended'}).waitFor();
  assert.ok(await page.locator('#pauseRecord').isDisabled());assert.ok(await page.locator('#stopRecord').isEnabled());
  await page.locator('#stopRecord').click();await pill.waitFor({state:'hidden'});assert.equal(await count('stop_recording'),2);
  await page.locator('#newRecord').click();await page.evaluate(()=>window.qa.missing=true);await page.locator('#captureRefresh').click();
  await page.locator('#captureHint').filter({hasText:'Install FFmpeg'}).waitFor();assert.ok(await start.isDisabled());assert.ok(await page.locator('#sourcePicker').isDisabled());
  await page.locator('#recordSkip').click();await modal.waitFor({state:'hidden'});
  assert.equal(errors.length,0,errors.join('\n'));
  console.log('PASS recorder UI: initial setup only, missing prerequisites, explicit consent, duplicate audio rejection, source selection, encoder test, cancelable countdown, pause/resume, local stop, retain-files cancel, start error and capture-failure recovery; no JS exceptions.');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});

