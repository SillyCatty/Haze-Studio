'use strict';
(()=> {
 const overlay=$('transformLayer'),toggle=$('transformToggle'),opts=$('transformOptions'),frame=$('frame'),stage=$('stage'),inner=$('videoInner');
 let editing=false,rectDrag=null;
 const min=.05;
 function normalize(r){const width=clamp(finite(r?.width,.86),min,1),height=clamp(finite(r?.height,.86),min,1);return {x:clamp(finite(r?.x,.07),0,1-width),y:clamp(finite(r?.y,.07),0,1-height),width,height,fit:['contain','cover','stretch'].includes(r?.fit)?r.fit:'stretch',lockAspect:!!r?.lockAspect}}
 function autoRect(s,w,h){
  let fw=(1-2*clamp(s.margin,0,.23))*w,fh=(1-2*clamp(s.margin,0,.23))*h;
  if(project&&!s.follow&&project.media.width>0){const ar=project.media.width/project.media.height;fw=Math.min(fw,fh*ar);fh=fw/ar}
  return normalize({x:(1-fw/w)/2,y:(1-fh/h)/2,width:fw/w,height:fh/h,fit:s.follow?'cover':'stretch',lockAspect:false})
 }
 const size=()=>({w:Math.max(1,parseFloat(stage.style.width)||stage.clientWidth),h:Math.max(1,parseFloat(stage.style.height)||stage.clientHeight)});
 function rectNow(){const s=project.style,{w,h}=size();return s.frameRect?normalize(s.frameRect):autoRect(s,w,h)}
 function place(s,w,h){
  const r=s.frameRect?normalize(s.frameRect):autoRect(s,w,h);const fw=r.width*w,fh=r.height*h,left=r.x*w,top=r.y*h;
  for(const el of [frame,overlay]){Object.assign(el.style,{left:left+'px',top:top+'px',width:fw+'px',height:fh+'px'})}
  let iw=fw,ih=fh;
  if(project&&r.fit==='contain'){const ar=project.media.width/project.media.height;iw=Math.min(fw,fh*ar);ih=iw/ar}
  inner.style.width=iw+'px';inner.style.height=ih+'px';
  vid.style.objectFit=r.fit==='stretch'?'fill':r.fit==='cover'?'cover':'contain';
  if(r.fit!=='cover')vid.style.objectPosition='50% 50%';
  overlay.classList.toggle('hidden',!editing||!project);stage.classList.toggle('transforming',editing&&!!project);
 }
 window.applyFrameTransform=place;
 window.mapFramePoint=event=>{if(!project)return null;const r=vid.getBoundingClientRect();const ar=project.media.width/project.media.height,fit=vid.style.objectFit;let dw=r.width,dh=r.height,ox=0,oy=0;
 if(fit==='cover'){dw=Math.max(r.width,r.height*ar);dh=Math.max(r.height,r.width/ar);const [px,py]=vid.style.objectPosition.split(' ').map(v=>finite(parseFloat(v),50)/100);ox=(dw-r.width)*px;oy=(dh-r.height)*py;}
 const x=(event.clientX-r.left+ox)/dw,y=(event.clientY-r.top+oy)/dh;if(x<0||x>1||y<0||y>1)return null;return{x,y}}

 function sync(){const r=project?.style.frameRect;toggle.classList.toggle('active',editing);const label=editing?'Done transforming':'Transform video';if(toggle.dataset.label!==label){toggle.dataset.label=label;toggle.textContent='';if(window.hazeIcon)toggle.append(window.hazeIcon('transform'));toggle.append(document.createTextNode(label));}opts.classList.toggle('hidden',!editing||!project);if(!project)return;const rr=r?normalize(r):rectNow();$('transformLock').checked=rr.lockAspect;$('transformFit').value=rr.fit;
 for(const [id,key] of [['frameX','x'],['frameY','y'],['frameWidth','width'],['frameHeight','height']]){if(document.activeElement!==$(id))$(id).value=(rr[key]*100).toFixed(1)}
 $('padding').disabled=!!r;window.syncHazeSelects?.()
 }
 window.syncTransformControls=sync;
 function show(active){if(active&&!requireProject())return;if(active){gesture('','');if(!project.style.frameRect){snapshot();project.style.frameRect=rectNow();saveSoon()}}editing=active;renderStyle();if(active)toast('Drag the video or any edge/corner. Lock aspect ratio if you want proportional resizing.')}
 window.toggleTransformTool=()=>show(!editing);window.endTransform=()=>{editing=false};toggle.addEventListener('click',()=>show(!editing));
 const oldShowTab=showTab;showTab=tab=>{if(tab!=='scene'&&editing){editing=false;renderStyle()}oldShowTab(tab)};const oldGesture=gesture;gesture=(v,label)=>{if(v&&editing){editing=false;renderStyle()}oldGesture(v,label)};
 $('resetTransform').onclick=()=>{if(!project)return;update(p=>p.style.frameRect=null);editing=false;renderStyle();toast('Frame reset to automatic layout')};
 $('transformFit').onchange=()=>update(p=>{p.style.frameRect=rectNow();p.style.frameRect.fit=$('transformFit').value});
 $('transformLock').onchange=()=>update(p=>{p.style.frameRect=rectNow();p.style.frameRect.lockAspect=$('transformLock').checked});
 // Resize by moving one or more edges around the opposite anchor.
 function resized(r,handle,dx,dy){
  if(handle==='move')return normalize({...r,x:r.x+dx,y:r.y+dy});
  const west=handle.includes('w'),east=handle.includes('e'),north=handle.includes('n'),south=handle.includes('s');
  if(!r.lockAspect){let x=r.x,y=r.y,w=r.width,h=r.height;if(west){const right=x+w;x=clamp(x+dx,0,right-min);w=right-x}if(east)w=clamp(w+dx,min,1-x);if(north){const bottom=y+h;y=clamp(y+dy,0,bottom-min);h=bottom-y}if(south)h=clamp(h+dy,min,1-y);return normalize({...r,x,y,width:w,height:h})}
  const ar=r.width/r.height,corner=(west||east)&&(north||south);let wantW=r.width;
  if(corner){const dw=(west?-dx:dx),dh=(north?-dy:dy)*ar;wantW+=Math.abs(dw/r.width)>=Math.abs(dh/r.width)?dw:dh}
  else if(west||east)wantW+=west?-dx:dx;else wantW+=(north?-dy:dy)*ar;
  const anchorX=west?r.x+r.width:east?r.x:r.x+r.width/2;
  const anchorY=north?r.y+r.height:south?r.y:r.y+r.height/2;
  const maxW=west?anchorX:east?1-anchorX:2*Math.min(anchorX,1-anchorX);
  const maxH=north?anchorY:south?1-anchorY:2*Math.min(anchorY,1-anchorY);
  const lower=Math.max(min,min*ar),upper=Math.max(lower,Math.min(maxW,maxH*ar));const width=clamp(wantW,lower,upper),height=width/ar;
  const x=west?anchorX-width:east?anchorX:anchorX-width/2,y=north?anchorY-height:south?anchorY:anchorY-height/2;
  return normalize({...r,x,y,width,height})
 }
 window.hazeResizeRect=resized; // Pure geometry helper, also used in synthetic UI checks.
 function field(id,key){$(id).addEventListener('change',()=>{if(!project)return;const r=rectNow(),v=finite($(id).value,r[key]*100)/100;let next;if(key==='width')next=resized(r,'e',v-r.width,0);else if(key==='height')next=resized(r,'s',0,v-r.height);else next=normalize({...r,[key]:v});update(p=>p.style.frameRect=next)})}
 field('frameX','x');field('frameY','y');field('frameWidth','width');field('frameHeight','height');
 function applyDrag(){if(!rectDrag||!project)return;rectDrag.raf=0;const d=rectDrag,dx=(d.x-d.startX)/d.stageW,dy=(d.y-d.startY)/d.stageH;project.style.frameRect=resized(d.start,d.handle,dx,dy);place(project.style,d.stageW,d.stageH);sync()}
 overlay.addEventListener('pointerdown',event=>{if(event.button!==0||!editing||!project)return;event.preventDefault();event.stopPropagation();const {w,h}=size();snapshot();rectDrag={id:event.pointerId,handle:event.target.closest('[data-handle]')?.dataset.handle||'move',start:rectNow(),startX:event.clientX,startY:event.clientY,x:event.clientX,y:event.clientY,stageW:w,stageH:h,raf:0};overlay.setPointerCapture(event.pointerId)});
 overlay.addEventListener('pointermove',event=>{if(!rectDrag||event.pointerId!==rectDrag.id)return;rectDrag.x=event.clientX;rectDrag.y=event.clientY;if(!rectDrag.raf)rectDrag.raf=requestAnimationFrame(applyDrag)});
 function finish(event){if(!rectDrag||event.pointerId!==rectDrag.id)return;const d=rectDrag;cancelAnimationFrame(d.raf);if(event.type==='pointercancel'){project.style.frameRect=d.start}else{d.x=event.clientX??d.x;d.y=event.clientY??d.y;applyDrag()}rectDrag=null;renderStyle();saveSoon()}
 overlay.addEventListener('pointerup',finish);overlay.addEventListener('pointercancel',finish);overlay.addEventListener('lostpointercapture',event=>{if(rectDrag){const d=rectDrag;cancelAnimationFrame(d.raf);applyDrag();rectDrag=null;renderStyle();saveSoon()}});
 overlay.addEventListener('keydown',e=>{if(!editing||!project||!['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(e.key))return;e.preventDefault();e.stopPropagation();const {w,h}=size(),step=e.shiftKey?10:1;const dx=(e.key==='ArrowRight'?step:e.key==='ArrowLeft'?-step:0)/w,dy=(e.key==='ArrowDown'?step:e.key==='ArrowUp'?-step:0)/h;const handle=e.target.closest('[data-handle]')?.dataset.handle||'move';update(p=>p.style.frameRect=resized(rectNow(),handle,dx,dy))});
 renderStyle();
})();
