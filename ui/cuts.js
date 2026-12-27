'use strict';
(()=>{
 const track=$('cutTrack'),btn=$('markCut');let anchor=null,selectedCut=-1,skipBusy=false,skipTimer=0;function clearSkip(){skipBusy=false;clearTimeout(skipTimer);skipTimer=0;vid.removeEventListener('seeked',clearSkip)}
 function merged(ranges,duration){
  const valid=(ranges||[]).filter(r=>Number.isFinite(+r.start)&&Number.isFinite(+r.end)).map(r=>({start:clamp(+r.start,0,duration),end:clamp(+r.end,0,duration)})).filter(r=>r.end-r.start>=.03).sort((a,b)=>a.start-b.start);
  const out=[];for(const r of valid){const p=out.at(-1);if(p&&r.start<=p.end+.02)p.end=Math.max(p.end,r.end);else out.push({...r})}return out
 }
 function removedDuration(p,ranges=p.cuts||[]){return ranges.reduce((t,r)=>t+Math.max(0,Math.min(p.trimEnd,r.end)-Math.max(p.trimStart,r.start)),0)}
 function addCuts(ranges){
  if(!project)throw Error('Open a video first.');
  const result=merged([...project.cuts||[],...ranges],project.media.duration);
  if(result.length>120)throw Error('Too many cut ranges (maximum 120). Use a longer minimum silence duration.');
  if(removedDuration(project,result)>=project.trimEnd-project.trimStart-.04)throw Error('That would remove your entire video. Keep at least a short section.');
  update(p=>p.cuts=result);
 }
 function markBtn(){btn.textContent='';if(window.hazeIcon)btn.append(window.hazeIcon('cut'));btn.append(document.createTextNode(anchor===null?'Cut':'Finish cut'));btn.classList.toggle('marking',anchor!==null)}
 window.resetCutMarker=()=>{anchor=null;selectedCut=-1;clearSkip();markBtn()};
 btn.onclick=()=>{if(!requireProject())return;if(anchor===null){anchor=vid.currentTime;markBtn();render();toast('Cut start marked. Move the playhead and finish cut.')}else{const other=vid.currentTime,a=Math.min(anchor,other),b=Math.max(anchor,other);anchor=null;markBtn();if(b-a<.03){render();return toast('Cut canceled; select a longer interval.')}try{addCuts([{start:a,end:b}]);toast('Section removed. You can restore it at any time.')}catch(e){toast(e,true)}render()}};
 function restore(i){if(!project||i<0||i>=(project.cuts||[]).length)return;update(p=>p.cuts.splice(i,1));selectedCut=-1;render()}
 window.restoreHazeCut=restore;window.clearHazeCuts=()=>{if(project)update(p=>p.cuts=[])};
 function render(){
  track.textContent='';document.querySelectorAll('.cut-anchor').forEach(el=>el.remove());
  if(!project)return;project.cuts??=[];const d=project.media.duration;
  for(const [i,r] of project.cuts.entries()){const b=document.createElement('button');b.className='cutblock'+(i===selectedCut?' selected':'');b.dataset.cutIndex=i;b.style.left=(r.start/d*100)+'%';b.style.width=Math.max(.2,(r.end-r.start)/d*100)+'%';b.title='Removed '+fmt(r.start)+'–'+fmt(r.end)+'; right-click to restore';b.textContent='Removed '+fmt(r.end-r.start);b.addEventListener('click',()=>{selectedCut=i;for(const child of track.children)child.classList.toggle('selected',child===b);b.focus({preventScroll:true})});b.addEventListener('keydown',e=>{if(e.key==='Delete'||e.key==='Backspace'){e.preventDefault();restore(i)}});b.ondblclick=()=>restore(i);track.append(b)}
  if(!project.cuts.length){const empty=document.createElement('span');empty.className='cut-empty';empty.textContent='Mark a cut or remove quiet sections from Audio';track.append(empty)}
  if(anchor!==null){const marker=document.createElement('div');marker.className='cut-anchor';marker.style.left=clamp(anchor/d,0,1)*100+'%';$('tracks').append(marker)}
  const remaining=Math.max(0,project.trimEnd-project.trimStart-removedDuration(project))/(project.speed||1);
  $('timelineInfo').textContent=project.zooms.length+' zooms · '+project.cuts.length+' cuts · output '+fmt(remaining);
 }
 window.renderHazeCuts=render;
 window.handlePlaybackCuts=()=>{if(!project||vid.paused||!effects||scrubState||skipBusy)return;const t=vid.currentTime;
  const cut=(project.cuts||[]).find(r=>t>=r.start&&t<r.end);let target=cut?.end;if(t<project.trimStart-.02)target=project.trimStart;
  if((target??t)>=project.trimEnd-.01){vid.pause();vid.currentTime=project.trimEnd;return}if(target!==undefined&&target>t+.01){skipBusy=true;vid.currentTime=target;vid.addEventListener('seeked',clearSkip,{once:true});clearTimeout(skipTimer);skipTimer=setTimeout(clearSkip,500)}
 };vid.addEventListener('timeupdate',window.handlePlaybackCuts);
 document.addEventListener('keydown',e=>{if(e.key==='Escape'&&anchor!==null){anchor=null;markBtn();render()}});
 const extrasUI=window.HazeExtras.init({getProject:()=>project,invoke,toast,video:vid,applySilences:addCuts,setCaptions:cues=>update(p=>p.captions=cues)});
 window.extrasProjectChanged=()=>{extrasUI.projectChanged();window.registerHazeSelects?.();window.syncHazeSelects?.()};
 markBtn();render();window.extrasProjectChanged();
})();
