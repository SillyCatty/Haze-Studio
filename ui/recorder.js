'use strict';
/* Recorder-specific controller. The first launch opens setup, never starts capture.
   All native calls run against a selected source only after explicit consent. */
(()=>{
 const modal=$('recordModal'),start=$('startRecord'),picker=$('sourcePicker'),hint=$('captureHint');
 const labels={libx264:'CPU / Software',h264_nvenc:'NVIDIA NVENC',h264_amf:'AMD AMF',h264_qsv:'Intel Quick Sync'};
 let sources=[],caps=null,phase='idle',generation=0,session=0,lastStatus=null,lastFailure='',pollTimer=0,openFrom=null,encoderTest=false;
 const fields=['sourcePicker','captureFps','captureResolution','encoder','mic','systemAudio','autoZoom','consent'].map($);
 const shown=()=>!modal.classList.contains('hidden');
 const ready=()=>phase==='idle'&&!!caps?.available&&picker.value!==''&&!!sources[Number(picker.value)]&&$('consent').checked&&!( $('mic').value&&$('mic').value===$('systemAudio').value );
 const sync=()=>{
  const locked=phase==='loading'||phase==='countdown'||phase==='launching'||encoderTest;
  for(const field of fields)field.disabled=locked||!caps?.available;
  $('captureRefresh').disabled=locked;
  $('testEncoder').disabled=locked||!caps?.available||!$('encoder').value;
  $('closeModal').disabled=phase==='launching';
  $('recordSkip').disabled=phase==='launching';
  start.disabled=!ready()||encoderTest;
  window.syncHazeSelects?.();
 };
 const message=(text,error=false)=>{hint.textContent=String(text);hint.classList.toggle('capture-error',error)};
 const option=(select,value,text)=>{const el=document.createElement('option');el.value=value;el.textContent=text;select.append(el);return el};
 function fillSources(){
  picker.replaceChildren();const blank=option(picker,'',sources.length?'Choose a display or window':'No visible capture sources');blank.selected=true;blank.disabled=true;
  const groups={monitor:document.createElement('optgroup'),window:document.createElement('optgroup')};
  groups.monitor.label='Whole displays';groups.window.label='Individual windows';
  sources.forEach((s,i)=>option(groups[s.kind]||groups.window,String(i),s.name+' ('+s.width+' x '+s.height+')'));
  for(const group of Object.values(groups))if(group.children.length)picker.append(group);
 }
 function fillCaps(){
  const prev=$('encoder').value;$('encoder').replaceChildren();
  for(const enc of caps?.encoders||[])if(labels[enc])option($('encoder'),enc,labels[enc]);
  $('encoder').value=(caps?.encoders||[]).includes(prev)?prev:(caps?.encoders?.[0]||'');
  for(const id of ['mic','systemAudio']){
   const select=$(id);select.replaceChildren();option(select,'','Off');
   for(const device of caps?.audioDevices||[])option(select,device.id,device.name);
   select.value='';
  }
  $('audioHint').textContent=caps?.audioError||((caps?.audioDevices?.length||0)+' audio device(s) found. Keep audio off unless wanted. For system audio, select an installed loopback device such as Stereo Mix.');
 }
 async function refresh(){
  const revision=++generation;phase='loading';caps=null;sources=[];$('consent').checked=false;fillSources();sync();message('Checking FFmpeg, encoders and local capture sources...');
  const [a,b]=await Promise.allSettled([invoke('capture_capabilities'),invoke('list_sources')]);
  if(revision!==generation||!shown())return;
  caps=a.status==='fulfilled'&&a.value?a.value:{available:false,error:'Could not check recording support. Install recent FFmpeg and FFprobe, add them to PATH, then restart Haze Studio.',encoders:[],audioDevices:[]};
  sources=b.status==='fulfilled'&&Array.isArray(b.value)?b.value:[];
  fillSources();fillCaps();phase='idle';
  if(!caps.available)message(caps.error||'Capture is unavailable. FFmpeg with gfxcapture and FFprobe are required.',true);
  else if(!sources.length)message('No visible display or window found. Open your intended source and refresh.',true);
  else message(sources.length+' source(s) available. Select one to enable recording.');
  sync();
 }
 function openSetup(){
  if(recording||busy)return;
  openFrom=document.activeElement;modal.classList.remove('hidden');phase='idle';start.textContent='Start recording';refresh();
  $('recordSkip').focus({preventScroll:true});
 }
 function dismiss(){
  if(phase==='launching')return;
  ++generation;phase='idle';encoderTest=false;$('consent').checked=false;start.textContent='Start recording';
  modal.classList.add('hidden');sync();if(openFrom?.isConnected)openFrom.focus({preventScroll:true});
 }
 $('newRecord').onclick=openSetup;$('closeModal').onclick=dismiss;$('recordSkip').onclick=dismiss;$('captureRefresh').onclick=refresh;
 for(const id of ['sourcePicker','captureFps','captureResolution','encoder','mic','systemAudio','autoZoom']){
  $(id).addEventListener('change',()=>{
   $('consent').checked=false;
   if($('mic').value&&$('mic').value===$('systemAudio').value)message('Choose two different audio inputs or turn one off.',true);
   else if(caps?.available)message('Review the selected source and audio configuration, then confirm recording.');
   sync();
  });
 }
 $('consent').onchange=sync;
 $('testEncoder').onclick=async()=>{
  if(encoderTest||phase!=='idle'||!caps?.available)return;
  const revision=generation;encoderTest=true;sync();message('Testing encoder with generated video (no screen or audio capture)...');
  try{await invoke('test_capture_encoder',{encoder:$('encoder').value});if(revision===generation&&shown())message('Encoder test passed. Review the capture settings before starting.')}
  catch(e){if(revision===generation&&shown())message('Encoder test failed; try another encoder. '+e,true)}
  finally{if(revision===generation){encoderTest=false;sync()}}
 };
 const wait=ms=>new Promise(r=>setTimeout(r,ms));
 start.onclick=async()=>{
  if(!ready()||encoderTest)return;
  const source=sources[Number(picker.value)],revision=++generation;
  const options={id:source.id,kind:source.kind,sourceName:source.name,processId:source.processId||0,fps:Number($('captureFps').value),
   resolution:Number($('captureResolution').value),encoder:$('encoder').value,mic:$('mic').value,systemAudio:$('systemAudio').value,
   autoZoom:$('autoZoom').checked,consent:true};
  phase='countdown';sync();
  for(let i=3;i>0;i--){
   start.textContent='Starting in '+i;message('Starting in '+i+'... Close this setup to cancel.');
   await wait(1000);
   if(revision!==generation||!shown()||phase!=='countdown')return;
  }
  phase='launching';recording=true;start.textContent='Starting recorder...';message('Opening selected source and waiting for video. This may take a few seconds.');sync();
  vid.pause();
  try{
   await invoke('start_recording',{options});
   phase='recording';lastStatus=null;lastFailure='';$('recordTime').textContent=fmt(0);$('recordLabel').textContent='Recording';
   $('pauseRecord').disabled=false;$('stopRecord').disabled=false;$('cancelRecord').disabled=false;window.setPauseIcon?.(false);
   modal.classList.add('hidden');$('recordPill').classList.remove('hidden');$('status').textContent='Recording: '+source.name;
   poll(++session);
  }catch(e){recording=false;phase='idle';message(e,true);$('consent').checked=false;toast(e,true);}
  finally{start.textContent='Start recording';sync();}
 };
 function activeControls(on){
  $('pauseRecord').disabled=!on||!!lastStatus?.failed;$('stopRecord').disabled=!on;$('cancelRecord').disabled=!on;
 }
 function status(s){
  lastStatus=s;
  $('recordTime').textContent=fmt(s.seconds);
  $('recordLabel').textContent=s.failed?'Capture ended':s.paused?'Paused':'Recording';
  $('recordPill').classList.toggle('recording-paused',!!s.paused||!!s.failed);
  if($('pauseRecord').dataset.paused!==String(s.paused)){$('pauseRecord').dataset.paused=String(s.paused);window.setPauseIcon?.(!!s.paused)}
  phase=s.failed?'failed':s.paused?'paused':'recording';activeControls(true);
  if(s.failed){const text=s.error||'Capture ended. Stop to retain recoverable footage.';if(text!==lastFailure){lastFailure=text;toast(text,true)}}
 }
 function ended(){
  recording=false;++session;clearTimeout(pollTimer);phase='idle';lastStatus=null;lastFailure='';
  $('recordPill').classList.add('hidden');$('recordPill').classList.remove('recording-paused');activeControls(false);sync();
 }
 async function poll(g){
  if(!recording||g!==session||['changing','saving'].includes(phase))return;
  try{
   const s=await invoke('recording_status');if(g!==session||!recording||['changing','saving'].includes(phase))return;
   if(!s){ended();toast('Recording session ended. Check your local project folder.',true);return}
   status(s);
  }catch(e){const text='Could not read recording status: '+e;if(lastFailure!==text){lastFailure=text;toast(text,true)}}
  finally{if(recording&&g===session&&!['changing','saving'].includes(phase))pollTimer=setTimeout(()=>poll(g),lastStatus?.paused||lastStatus?.failed?750:250)}
 }
 $('pauseRecord').onclick=async()=>{
  if(!recording||!lastStatus||lastStatus.failed||['changing','saving'].includes(phase))return;
  const wasPaused=lastStatus.paused;phase='changing';activeControls(false);clearTimeout(pollTimer);++session;
  $('recordLabel').textContent=wasPaused?'Resuming...':'Pausing...';
  try{await invoke(wasPaused?'resume_recording':'pause_recording')}
  catch(e){toast(e,true)}
  finally{if(recording){phase=wasPaused?'recording':'paused';activeControls(true);poll(session)}}
 };
 async function finish(cancel){
  if(!recording||['changing','saving','launching'].includes(phase))return;
  const recovered=!!lastStatus?.failed;phase='saving';clearTimeout(pollTimer);++session;activeControls(false);
  $('recordLabel').textContent=cancel?'Keeping files...':'Saving recording...';$('status').textContent=cancel?'Finishing local session...':'Preparing editor...';
  try{
   const value=await invoke(cancel?'cancel_recording':'stop_recording');ended();
   if(cancel)toast('Recording files retained: '+value);
   else if(value){await open(value);toast(recovered?'Playable footage recovered locally. Original segments retained.':'Recording saved locally')}
  }catch(e){
   // A transport failure can leave the recording running; do not hide the
   // indicator until the native session is actually gone.
   let s=null;try{s=await invoke('recording_status')}catch{}
   if(s){recording=true;status(s);poll(session)}else ended();
   toast(e,true);
  }
 }
 $('stopRecord').onclick=()=>finish(false);$('cancelRecord').onclick=()=>finish(true);
 window.addEventListener('keydown',e=>{
  if(!shown()||e.defaultPrevented)return;
  if(e.key==='Escape'&&$('popupLayer').classList.contains('hidden')){e.preventDefault();e.stopPropagation();dismiss()}
  if(e.key==='Tab'&&$('popupLayer').classList.contains('hidden')){
   const elements=[...modal.querySelectorAll('button:not(:disabled),input:not(:disabled),select:not(:disabled)')].filter(el=>el.getClientRects().length&&getComputedStyle(el).visibility!=='hidden'&&!el.classList.contains('native-select'));
   if(!elements.length)return;const first=elements[0],last=elements.at(-1);
   if(e.shiftKey&&document.activeElement===first){e.preventDefault();last.focus()}else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first.focus()}
  }
 });
 window.addEventListener('beforeunload',event=>{if(recording||phase==='launching'){event.preventDefault();event.returnValue='Stop recording before closing.'}});
 window.__TAURI__.event.listen('capture-close-blocked',()=>toast('Stop recording or wait until the current recording is saved before closing.',true));
 // Initial launch is recorder setup, not an automatically started capture.
 openSetup();
})();
