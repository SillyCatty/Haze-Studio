/* Original, local audio and caption tools for Haze Studio. */
(() => {
  'use strict';
  function init({getProject, invoke, toast, video = document.getElementById('video'), applySilences, setCaptions}) {
    const pane = document.querySelector('[data-pane="audio"]');
    const stage = document.getElementById('stage');
    if (!pane || !stage || !video || document.getElementById('hazeExtras')) return null;
    const panel = document.createElement('section');
    panel.id = 'hazeExtras';
    panel.innerHTML = '<div class="sectionline"></div><label>Waveform &amp; silence</label>' +
      '<p class="muted">Analyze your selected audio track locally. Quiet segments are suggested, never removed automatically. Check the selected track before cutting.</p>' +
      '<label for="extrasTrack">Audio track</label><select id="extrasTrack" aria-label="Audio track"></select>' +
      '<div class="row"><label for="extrasThreshold">Silence threshold</label><span id="extrasThresholdValue">-42 dB</span></div>' +
      '<input type="range" id="extrasThreshold" min="-70" max="-20" value="-42">' +
      '<div class="row"><label for="extrasLength">Minimum pause (s)</label><input id="extrasLength" type="number" min=".1" max="60" step=".1" value=".6"></div>' +
      '<button class="wide" id="extrasAnalyze">Analyze audio</button>' +
      '<p id="extrasAudioSummary" class="muted" role="status">No audio analysis yet</p><p id="extrasLevelSummary" class="muted" hidden></p>' +
      '<canvas id="extrasWave" class="extras-wave" width="384" height="76" title="Click to seek" aria-label="Audio waveform" hidden></canvas>' +
      '<div id="extrasIntervals" class="extras-list"></div><div class="row"><label for="extrasPausePad">Keep pause edges (s)</label><input id="extrasPausePad" type="number" min="0" max="2" step=".05" value="0"></div><button class="wide" id="extrasApply" disabled>Remove detected silence</button>' +
      '<div class="sectionline"></div><label>Captions</label>' +
      '<p class="muted">Add or edit subtitles manually, or import an existing SubRip (.srt) file. Preview and export synchronized captions.</p>' +
      '<div class="extras-actions"><button id="extrasAdd">+ New caption</button><button id="extrasImport">Import .srt</button></div>' +
      '<label class="toggle"><input id="extrasVisible" type="checkbox" checked><span>Preview subtitles</span></label>' +
      '<p class="muted" id="extrasCaptionSummary" role="status">No subtitles imported</p>' +
      '<div class="extras-actions"><button id="extrasExport" disabled>Save .srt</button><button id="extrasClear" disabled>Clear</button></div>' +
      '<label for="extrasCaptionSearch">Find captions</label><input id="extrasCaptionSearch" type="search" placeholder="Search caption text..." autocomplete="off"><div id="extrasCueList" class="extras-list"></div>' +
      '<div id="extrasCaptionEditor" class="extras-caption-editor" hidden><label id="extrasEditLabel">New caption</label>' +
      '<div class="extras-times"><div><label for="extrasCueStart">Start (s)</label><input id="extrasCueStart" type="number" min="0" step=".01"></div><div><label for="extrasCueEnd">End (s)</label><input id="extrasCueEnd" type="number" min="0" step=".01"></div></div>' +
      '<div class="extras-actions"><button id="extrasStartHere">Start here</button><button id="extrasEndHere">End here</button></div>' +
      '<label for="extrasCueText">Caption text</label><textarea id="extrasCueText" rows="3" maxlength="4000" placeholder="Type a caption..."></textarea>' +
      '<p id="extrasCueError" class="extras-error" role="status"></p><div class="extras-actions"><button class="primary" id="extrasSaveCue">Save caption</button><button id="extrasCancelCue">Cancel</button></div>' +
      '<div class="extras-actions"><button id="extrasDuplicateCue">Duplicate</button><button id="extrasDeleteCue">Delete</button></div></div>';
    pane.append(panel);
    const overlay = document.createElement('div');
    overlay.className = 'extras-caption-overlay';
    overlay.hidden = true;
    overlay.setAttribute('aria-hidden', 'true');
    stage.append(overlay);
    const el = id => panel.querySelector('#' + id);
    const analysisButton = el('extrasAnalyze'), canvas = el('extrasWave'), trackSelect = el('extrasTrack');
    const summary = el('extrasAudioSummary'), intervalList = el('extrasIntervals'), applyButton = el('extrasApply');
    const visible = el('extrasVisible'), captionSummary = el('extrasCaptionSummary');
    const cueList = el('extrasCueList'), importButton = el('extrasImport');
    const exportButton = el('extrasExport'), clearButton = el('extrasClear');
    const addButton = el('extrasAdd'), search = el('extrasCaptionSearch'), editor = el('extrasCaptionEditor');
    const cueStart = el('extrasCueStart'), cueEnd = el('extrasCueEnd'), cueText = el('extrasCueText'), cueError = el('extrasCueError');
    const levelSummary = el('extrasLevelSummary'), pausePad = el('extrasPausePad');
    let key = null, result = null, cues = [], maxEndTree = new Float64Array(0), treeBase = 1, job = 0, activeJob = false, importPending = false, editIndex = -1;
    const maxCues = 20000;
    const projectKey = p => p ? [p.folder,p.source].join('|') : '';
    const seconds = t => Math.max(0, +t||0);
    const timeLabel = t => {const ticks=Math.round(seconds(t)*10);return Math.floor(ticks/600)+':'+((ticks%600)/10).toFixed(1).padStart(4,'0')};
    const fail = err => toast?.(String(err),true);
    function makeSeekButton(start, end, description, onSelect) {
      const row = document.createElement('button');
      row.type = 'button'; row.className = 'extras-listitem';
      const when = document.createElement('span');
      when.textContent = timeLabel(start)+' - '+timeLabel(end);
      row.append(when);
      if (description) {
        const content = document.createElement('small');
        content.textContent = description;
        row.append(content);
      }
      row.addEventListener('click', () => {if (getProject()){video.currentTime = start;onSelect?.();}});
      return row;
    }
    function cutIntervals() {
      const pad = Math.max(0,Math.min(2,Number(pausePad.value)||0));
      return (result?.silences||[]).map(s=>({start:s.start+pad,end:s.end-pad})).filter(s=>s.end-s.start>=.04);
    }
    function syncApply() {
      applyButton.disabled = !result?.audibleIntervals?.length || !cutIntervals().length || !applySilences;
    }
    function renderAudio() {
      intervalList.replaceChildren();
      canvas.hidden = !result;
      syncApply(); levelSummary.hidden=true;
      if (!result) { summary.textContent='No audio analysis yet'; return; }
      const silences = result.silences || [];
      summary.textContent = silences.length + ' quiet segment' + (silences.length === 1 ? '' : 's') + ' \u00b7 ' +
        timeLabel(silences.reduce((sum,s)=>sum+s.end-s.start,0))+' quiet';
      if (Number.isFinite(result.peakAmplitude) && Number.isFinite(result.rmsAmplitude)) {
        const db = value => value<=0 ? '-inf' : (20*Math.log10(value)).toFixed(1);
        levelSummary.textContent='Mono sample peak: '+db(result.peakAmplitude)+' dBFS | RMS: '+db(result.rmsAmplitude)+' dBFS';
        if(result.nearFullScaleRatio>0)levelSummary.textContent+=' | '+(result.nearFullScaleRatio*100).toFixed(2)+'% near full scale';
        levelSummary.hidden=false;
      }
      const fragment = document.createDocumentFragment();
      for (const item of silences.slice(0,100)) fragment.append(makeSeekButton(item.start,item.end,'Low audio level'));
      intervalList.append(fragment);
      if (silences.length > 100) {
        const note = document.createElement('small'); note.textContent='Showing first 100 segments'; intervalList.append(note);
      }
      const ctx = canvas.getContext('2d');
      if (!ctx || !(result.duration>0)) return;
      const w=canvas.width,h=canvas.height;
      ctx.clearRect(0,0,w,h);
      ctx.fillStyle='#b1e4d419';
      for(const s of silences) ctx.fillRect(s.start/result.duration*w, 0, (s.end-s.start)/result.duration*w,h);
      const samples=result.waveform || [], xStep=w/Math.max(1,samples.length);
      ctx.fillStyle='#b1e4d4';
      samples.forEach((value,i)=>{
        const amplitude=Math.max(0,Math.min(1,Number(value)||0)), bar=Math.max(1,Math.sqrt(amplitude)*(h-8));
        ctx.fillRect(i*xStep,(h-bar)/2,Math.max(1,xStep-1),bar);
      });
    }
    // Interval max tree: at most three active cues found without scanning old subtitles.
    function captionTimeline() {
      treeBase=1;while(treeBase<cues.length)treeBase*=2;
      maxEndTree=new Float64Array(treeBase*2);
      for(let i=0;i<cues.length;i++)maxEndTree[treeBase+i]=cues[i].end;
      for(let i=treeBase-1;i>0;i--)maxEndTree[i]=Math.max(maxEndTree[i*2],maxEndTree[i*2+1]);
    }
    function activeCues(last,t) {
      const lines=[];
      function visit(node,left,right) {
        if(left>=last||lines.length>=3||maxEndTree[node]<=t)return;
        if(right-left===1){if(cues[left])lines.unshift(cues[left].text);return;}
        const middle=(left+right)>>1;
        visit(node*2+1,middle,right);visit(node*2,left,middle);
      }
      if(last>0)visit(1,0,treeBase);
      return lines;
    }
    function closeEditor() {
      editIndex=-1; editor.hidden=true; cueError.textContent='';
    }
    function renderCueList() {
      cueList.replaceChildren();
      captionSummary.textContent = cues.length ? cues.length+' caption'+(cues.length===1?'':'s') : 'No subtitles imported';
      clearButton.disabled = exportButton.disabled = !cues.length;
      addButton.disabled=!getProject()||cues.length>=maxCues;
      search.disabled=!cues.length;
      const query=search.value.toLocaleLowerCase().trim();
      const matches=[];let matchCount=0;
      for(let index=0;index<cues.length;index++){
        const c=cues[index];
        if(!query||c.text.toLocaleLowerCase().includes(query)){matchCount++;if(matches.length<100)matches.push([index,c]);}
      }
      const fragment=document.createDocumentFragment();
      for(const [index,c] of matches){
        const row=makeSeekButton(c.start,c.end,c.text,()=>editCue(index));
        if(index===editIndex&&!editor.hidden){row.classList.add('extras-selected');row.setAttribute('aria-current','true');}
        fragment.append(row);
      }
      cueList.append(fragment);
      if(matchCount>100||query&&!matchCount) {
        const note=document.createElement('small'); note.textContent=matchCount?'Showing first 100 matches. Search for specific text.':'No captions match.'; cueList.append(note);
      }
      captionTimeline(); renderCaption();
    }
    const currentLimit = () => Math.max(0, Number(getProject()?.media?.duration)||0);
    function editCue(index=-1, duplicate=false) {
      if(!getProject()||!currentLimit())return;
      const duration=currentLimit(), previous=cues[index];
      const start = duplicate && previous ? Math.min(Math.max(0,duration-.05),previous.end) : Math.min(Math.max(0,duration-.05),seconds(video.currentTime));
      editIndex = duplicate ? -1 : index;
      cueStart.value=(previous&&!duplicate?previous.start:start).toFixed(3);
      cueEnd.value=(previous&&!duplicate?previous.end:Math.min(duration,start+(previous?previous.end-previous.start:2))).toFixed(3);
      cueText.value=previous?.text || '';
      el('extrasEditLabel').textContent=editIndex>=0?'Edit caption':'New caption';
      el('extrasDeleteCue').hidden=el('extrasDuplicateCue').hidden=editIndex<0;
      cueStart.max=cueEnd.max=String(duration); cueError.textContent='';
      editor.hidden=false;
      renderCueList();
      cueText.focus({preventScroll:true}); editor.scrollIntoView({block:'nearest'});
    }
    function saveCue() {
      if(editor.hidden||!getProject())return;
      const start=Number(cueStart.value), end=Number(cueEnd.value), text=cueText.value.trim();
      if(cueStart.value===''||cueEnd.value===''||!Number.isFinite(start)||!Number.isFinite(end)||start<0||end>currentLimit()+.0005||end-start<.001){
        cueError.textContent='Enter a valid start and end within the video.';return;
      }
      if(!text||text.length>4000||text.includes('\0')){cueError.textContent='Enter caption text (up to 4,000 characters).';return;}
      if(editIndex<0&&cues.length>=maxCues){cueError.textContent='Caption limit reached.';return;}
      const next=cues.slice(), cue={start,end,text};
      if(editIndex>=0)next[editIndex]=cue;else next.push(cue);
      closeEditor();setCues(next);toast?.('Caption saved.');
    }
    function renderCaption() {
      if(!visible.checked||!cues.length||key!==projectKey(getProject())) {overlay.hidden=true;return;}
      const t=seconds(video.currentTime);
      let lo=0, hi=cues.length;
      while(lo<hi) {const mid=(lo+hi)>>1; if(cues[mid].start<=t)lo=mid+1; else hi=mid;}
      const text=activeCues(lo,t).join('\n');
      if(overlay.textContent!==text)overlay.textContent=text;
      overlay.hidden=!text;
    }
    function projectChanged() {
      const p=getProject(), next=projectKey(p);
      if(next===key) {
        if(Array.isArray(p?.captions) && p.captions!==cues){cues=p.captions;closeEditor();renderCueList();}
        return;
      }
      key=next;++job;result=null;search.value='';closeEditor();
      cues=Array.isArray(p?.captions) ? p.captions : [];
      trackSelect.replaceChildren();
      const count=Math.max(0,Math.min(64,Number(p?.media?.audioTracks)||0));
      for(let n=0;n<Math.max(1,count);n++){
        const option=document.createElement('option');
        option.value=n; option.textContent='Track '+(n+1); trackSelect.append(option);
      }
      trackSelect.disabled=!p||count<2||activeJob;
      analysisButton.disabled=!p||count===0||activeJob;
      importButton.disabled=!p||importPending;
      renderAudio();renderCueList();
    }
    function setCues(value) {
      const next=Array.isArray(value)?value.slice().sort((a,b)=>a.start-b.start||a.end-b.end):[];
      cues=next;if(setCaptions)setCaptions(next);renderCueList();
    }
    analysisButton.addEventListener('click',async()=>{
      if(activeJob||!getProject())return;
      projectChanged();
      const source=getProject(), expected=key, token=++job;
      activeJob=true;analysisButton.disabled=true;trackSelect.disabled=true;
      el('extrasThreshold').disabled=el('extrasLength').disabled=true;
      result=null;renderAudio();
      analysisButton.textContent='Analyzing...';summary.textContent='Scanning selected track...';
      try{
        const data = await invoke('analyze_audio',{project:source,options:{
          trackIndex:Number(trackSelect.value),thresholdDb:Number(el('extrasThreshold').value),
          minSilenceSeconds: Number(el('extrasLength').value),bins:192
        }});
        if(token===job&&expected===projectKey(getProject())){result=data;renderAudio();}
      }catch(err){
        if(expected===projectKey(getProject())){summary.textContent='Audio analysis unavailable';fail(err);}
      }finally{
        activeJob=false;analysisButton.textContent='Analyze audio';
        el('extrasThreshold').disabled=el('extrasLength').disabled=false;
        const p=getProject(), count=Number(p?.media?.audioTracks)||0;
        analysisButton.disabled=!p||count===0;trackSelect.disabled=!p||count<2;
      }
    });
    applyButton.addEventListener('click',()=>{
      if(!result||!getProject()||!applySilences||!result.audibleIntervals?.length)return;
      try {const cuts=cutIntervals();if(cuts.length){applySilences(cuts);toast?.('Detected quiet segments added as cuts.');}} catch(err) { fail(err); }
    });
    function invalidateAudio(){++job;result=null;renderAudio();}
    el('extrasThreshold').addEventListener('input',()=>{el('extrasThresholdValue').textContent=el('extrasThreshold').value+' dB';invalidateAudio();});
    el('extrasLength').addEventListener('input',invalidateAudio);
    trackSelect.addEventListener('change',invalidateAudio);
    pausePad.addEventListener('input',syncApply);
    canvas.addEventListener('click',event=>{
      if(!result||!getProject())return;
      const bounds=canvas.getBoundingClientRect();
      video.currentTime=Math.max(0,Math.min(1,(event.clientX-bounds.left)/bounds.width))*result.duration;
    });
    importButton.addEventListener('click',async()=>{
      if(importPending||!getProject())return;
      projectChanged();const expected=key; importPending=true;importButton.disabled=true;
      try{
        const value=await invoke('import_srt',{project:getProject()});
        if(value&&expected===projectKey(getProject())){closeEditor();search.value='';setCues(value);}
      }catch(err){fail(err)}
      finally{importPending=false;importButton.disabled=!getProject();}
    });
    exportButton.addEventListener('click',async()=>{
      if(!getProject()||!cues.length)return;
      exportButton.disabled=true;
      try{
        const path=await invoke('export_srt',{project:getProject(),cues});
        if(path)toast?.('Subtitle sidecar saved.');
      }catch(err){fail(err)}
      finally{exportButton.disabled=!cues.length;}
    });
    clearButton.addEventListener('click',()=>{closeEditor();search.value='';setCues([]);});
    addButton.addEventListener('click',()=>editCue());
    search.addEventListener('input',renderCueList);
    el('extrasStartHere').addEventListener('click',()=>{cueStart.value=seconds(video.currentTime).toFixed(3)});
    el('extrasEndHere').addEventListener('click',()=>{cueEnd.value=seconds(video.currentTime).toFixed(3)});
    el('extrasSaveCue').addEventListener('click',saveCue);
    el('extrasCancelCue').addEventListener('click',()=>{closeEditor();renderCueList()});
    el('extrasDuplicateCue').addEventListener('click',()=>editCue(editIndex,true));
    el('extrasDeleteCue').addEventListener('click',()=>{
      if(editIndex<0)return;
      const next=cues.filter((_,index)=>index!==editIndex);closeEditor();setCues(next);
    });
    cueText.addEventListener('keydown',e=>{if((e.ctrlKey||e.metaKey)&&e.key==='Enter'){e.preventDefault();e.stopPropagation();saveCue();}});
    visible.addEventListener('change',renderCaption);
    video.addEventListener('loadedmetadata',projectChanged);
    video.addEventListener('timeupdate',renderCaption);
    video.addEventListener('seeked',renderCaption);
    projectChanged();
    return {projectChanged};
  }
  window.HazeExtras = {init};
})();


