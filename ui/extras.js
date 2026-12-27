/* Independent local-audio and caption inspector for Haze Capture. */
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
      '<div class="row"><label for="extrasThreshold">Silence threshold</label><span id="extrasThresholdValue">−42 dB</span></div>' +
      '<input type="range" id="extrasThreshold" min="-70" max="-20" value="-42">' +
      '<div class="row"><label for="extrasLength">Minimum pause (s)</label><input id="extrasLength" type="number" min=".1" max="60" step=".1" value=".6"></div>' +
      '<button class="wide" id="extrasAnalyze">Analyze audio</button>' +
      '<p id="extrasAudioSummary" class="muted" role="status">No audio analysis yet</p>' +
      '<canvas id="extrasWave" class="extras-wave" width="384" height="76" title="Click to seek" aria-label="Audio waveform" hidden></canvas>' +
      '<div id="extrasIntervals" class="extras-list"></div><button class="wide" id="extrasApply" disabled>Remove detected silence</button>' +
      '<div class="sectionline"></div><label>Captions</label>' +
      '<p class="muted">Import an existing SubRip (.srt) file. Preview subtitles and export a synchronized SRT sidecar.</p>' +
      '<button class="wide" id="extrasImport">Import .srt captions</button>' +
      '<label class="toggle"><input id="extrasVisible" type="checkbox" checked><span>Preview subtitles</span></label>' +
      '<p class="muted" id="extrasCaptionSummary" role="status">No subtitles imported</p>' +
      '<div class="extras-actions"><button id="extrasExport" disabled>Save .srt</button><button id="extrasClear" disabled>Clear</button></div>' +
      '<div id="extrasCueList" class="extras-list"></div>';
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
    let key = null, result = null, cues = [], latestEnds = [], job = 0, activeJob = false, importPending = false;
    const projectKey = p => p ? [p.folder,p.source].join('|') : '';
    const seconds = t => Math.max(0, +t||0);
    const timeLabel = t => {t=seconds(t);const min=Math.floor(t/60);return min+':'+(t%60).toFixed(1).padStart(4,'0')};
    const fail = err => toast?.(String(err),true);
    function makeSeekButton(start, end, description) {
      const row = document.createElement('button');
      row.type = 'button'; row.className = 'extras-listitem';
      const when = document.createElement('span');
      when.textContent = timeLabel(start)+' – '+timeLabel(end);
      row.append(when);
      if (description) {
        const content = document.createElement('small');
        content.textContent = description;
        row.append(content);
      }
      row.addEventListener('click', () => {if (getProject()) video.currentTime = start;});
      return row;
    }
    function renderAudio() {
      intervalList.replaceChildren();
      canvas.hidden = !result;
      applyButton.disabled = !result?.silences?.length || !result?.audibleIntervals?.length || !applySilences;
      if (!result) {
        summary.textContent='No audio analysis yet';
        return;
      }
      const silences = result.silences || [];
      summary.textContent = silences.length + ' quiet segment' + (silences.length === 1 ? '' : 's') + ' · ' +
        timeLabel(silences.reduce((sum,s)=>sum+s.end-s.start,0))+' quiet';
      const fragment = document.createDocumentFragment();
      for (const item of silences.slice(0,100)) fragment.append(makeSeekButton(item.start,item.end,'Low audio level'));
      intervalList.append(fragment);
      if (silences.length > 100) {
        const note = document.createElement('small'); note.textContent='Showing first 100 segments'; intervalList.append(note);
      }
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      const w=canvas.width,h=canvas.height;
      ctx.clearRect(0,0,w,h);
      ctx.fillStyle='#b1e4d419';
      for(const s of silences) {
        ctx.fillRect(s.start/result.duration*w, 0, (s.end-s.start)/result.duration*w,h);
      }
      const samples=result.waveform || [], xStep=w/Math.max(1,samples.length);
      ctx.fillStyle='#b1e4d4';
      samples.forEach((value,i)=>{
        const amplitude=Math.max(0,Math.min(1,Number(value)||0));
        const bar=Math.max(1,Math.sqrt(amplitude)*(h-8));
        ctx.fillRect(i*xStep,(h-bar)/2,Math.max(1,xStep-1),bar);
      });
    }
    function captionTimeline() {
      latestEnds = [];
      let maximum=0;
      for(const c of cues) { maximum=Math.max(maximum,c.end); latestEnds.push(maximum); }
    }
    function renderCueList() {
      cueList.replaceChildren();
      captionSummary.textContent = cues.length ? cues.length+' caption'+(cues.length===1?'':'s') : 'No subtitles imported';
      clearButton.disabled = exportButton.disabled = !cues.length;
      const fragment=document.createDocumentFragment();
      for(const c of cues.slice(0,100)) fragment.append(makeSeekButton(c.start,c.end,c.text));
      cueList.append(fragment);
      if(cues.length>100) {
        const note=document.createElement('small'); note.textContent='Showing first 100 captions'; cueList.append(note);
      }
      captionTimeline();
      renderCaption();
    }
    function renderCaption() {
      if(!visible.checked||!cues.length||key!==projectKey(getProject())) {
        overlay.hidden=true;
        return;
      }
      const t=seconds(video.currentTime);
      let lo=0, hi=cues.length;
      while(lo<hi) {const mid=(lo+hi)>>1; if(cues[mid].start<=t)lo=mid+1; else hi=mid;}
      const lines=[];
      for(let i=lo-1;i>=0&&latestEnds[i]>t&&lines.length<3;i--) {
        if(cues[i].end>t) lines.unshift(cues[i].text);
      }
      const text=lines.join('\n');
      if(overlay.textContent!==text)overlay.textContent=text;
      overlay.hidden=!text;
    }
    function projectChanged() {
      const p=getProject(), next=projectKey(p);
      if(next===key) {
        if(Array.isArray(p?.captions) && p.captions!==cues){
          cues=p.captions;
          renderCueList();
        }
        return;
      }
      key=next;
      ++job;
      result=null;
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
      renderAudio();
      renderCueList();
    }
    function setCues(value) {
      if(setCaptions)setCaptions(value);
      cues=Array.isArray(value)?value:[];
      renderCueList();
    }
    analysisButton.addEventListener('click',async()=>{
      if(activeJob||!getProject())return;
      projectChanged();
      const source=getProject(), expected=key, token=++job;
      activeJob=true;analysisButton.disabled=true;trackSelect.disabled=true;
      analysisButton.textContent='Analyzing…';summary.textContent='Scanning selected track…';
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
        const p=getProject(), count=Number(p?.media?.audioTracks)||0;
        analysisButton.disabled=!p||count===0;trackSelect.disabled=!p||count<2;
      }
    });
    applyButton.addEventListener('click',()=>{
      if(!result||!getProject()||!applySilences)return;
      if(!result.audibleIntervals?.length)return;
      try { applySilences(result.silences); toast?.('Detected quiet segments added as cuts.'); } catch(err) { fail(err); }
    });
    el('extrasThreshold').addEventListener('input',()=>{el('extrasThresholdValue').textContent=el('extrasThreshold').value+' dB';});
    canvas.addEventListener('click',event=>{
      if(!result||!getProject())return;
      const bounds=canvas.getBoundingClientRect();
      video.currentTime=Math.max(0,Math.min(1,(event.clientX-bounds.left)/bounds.width))*result.duration;
    });
    importButton.addEventListener('click',async()=>{
      if(importPending||!getProject())return;
      projectChanged();
      const expected=key; importPending=true;importButton.disabled=true;
      try{
        const value=await invoke('import_srt',{project:getProject()});
        if(value&&expected===projectKey(getProject()))setCues(value);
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
    clearButton.addEventListener('click',()=>setCues([]));
    visible.addEventListener('change',renderCaption);
    video.addEventListener('loadedmetadata',projectChanged);
    video.addEventListener('timeupdate',renderCaption);
    video.addEventListener('seeked',renderCaption);
    projectChanged();
    return {projectChanged};
  }
  window.HazeExtras = {init};
})();


