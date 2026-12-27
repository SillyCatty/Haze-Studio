use crate::{engine::{command,probe,run,proxy},model::*};
use serde::{Deserialize,Serialize};
use std::{fs,io::{Read,Write},path::{Path,PathBuf},process::{Child,Stdio,Output},
 sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}},thread,time::{Instant,Duration}};

#[derive(Clone,Serialize,Deserialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct Source {
 pub id:u64,pub kind:String,pub name:String,pub x:i32,pub y:i32,pub width:i32,pub height:i32,
 #[serde(default)] pub process_id:u32,
}

#[cfg(windows)]
pub fn sources()->Vec<Source>{
 use windows_sys::Win32::{Foundation::{BOOL,HWND,LPARAM,RECT},Graphics::Gdi::{EnumDisplayMonitors,HDC,HMONITOR},UI::WindowsAndMessaging::{EnumWindows,IsWindowVisible,IsIconic,GetWindowTextW,GetWindowRect,GetWindowThreadProcessId}};
 unsafe extern "system" fn monitor(h:HMONITOR,_dc:HDC,r:*mut RECT,arg:LPARAM)->BOOL{
  if !r.is_null(){
   let list=&mut *(arg as *mut Vec<Source>);let r=&*r;
   let (w,hg)=(r.right-r.left,r.bottom-r.top);
   if w>0&&hg>0{list.push(Source{id:h as usize as u64,kind:"monitor".into(),name:format!("Display {} ({} x {})",list.len()+1,w,hg),x:r.left,y:r.top,width:w,height:hg,process_id:0});}
  }1
 }
 unsafe extern "system" fn window(h:HWND,arg:LPARAM)->BOOL{
  if IsWindowVisible(h)==0||IsIconic(h)!=0{return 1}
  let mut pid=0;GetWindowThreadProcessId(h,&mut pid);if pid==0||pid==std::process::id(){return 1}
  let mut r:RECT=std::mem::zeroed();if GetWindowRect(h,&mut r)==0||r.right-r.left<200||r.bottom-r.top<140{return 1}
  let mut name=[0u16;512];let len=GetWindowTextW(h,name.as_mut_ptr(),name.len() as i32);
  if len>0{let list=&mut *(arg as *mut Vec<Source>);list.push(Source{id:h as usize as u64,kind:"window".into(),name:String::from_utf16_lossy(&name[..len as usize]),x:r.left,y:r.top,width:r.right-r.left,height:r.bottom-r.top,process_id:pid});}
  1
 }
 let mut list=Vec::<Source>::new();unsafe{
  let arg=&mut list as *mut _ as LPARAM;EnumDisplayMonitors(std::ptr::null_mut(),std::ptr::null_mut(),Some(monitor),arg);
  EnumWindows(Some(window),arg);
 }
 list
}
#[cfg(not(windows))]pub fn sources()->Vec<Source>{vec![]}

#[derive(Clone,Serialize,Debug,PartialEq,Eq)]
#[serde(rename_all="camelCase")]
pub struct AudioDevice { pub id:String,pub name:String }

#[derive(Clone,Serialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct Capabilities {
 pub available:bool,pub encoders:Vec<String>,pub audio_devices:Vec<AudioDevice>,
 pub error:Option<String>,pub audio_error:Option<String>,
}

// Listing and probing startup prerequisites must be bounded. FFmpeg never
// touches a real capture input for these checks.
fn bounded(program:&str,args:&[&str],limit:Duration)->Result<Output,String>{
 let mut child=command(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
  .map_err(|e|format!("{program}: {e}. Install a recent FFmpeg and add it to PATH."))?;
 let stdout=child.stdout.take().ok_or("Could not read diagnostic output")?;
 let stderr=child.stderr.take().ok_or("Could not read diagnostic output")?;
 fn read(mut pipe:impl Read)->Vec<u8>{let mut data=Vec::new();let _=pipe.by_ref().take(2*1024*1024).read_to_end(&mut data);data}
 let a=thread::spawn(move||read(stdout));let b=thread::spawn(move||read(stderr));
 let deadline=Instant::now()+limit;
 let status=loop{
  match child.try_wait(){
   Ok(Some(v))=>break v,
   Ok(None) if Instant::now()<deadline=>thread::sleep(Duration::from_millis(40)),
   _=>{let _=child.kill();let _=child.wait();let _=a.join();let _=b.join();return Err(format!("{program} diagnostic timed out."));}
  }
 };
 Ok(Output{status,stdout:a.join().unwrap_or_default(),stderr:b.join().unwrap_or_default()})
}

const ENCODERS:[&str;4]=["libx264","h264_nvenc","h264_amf","h264_qsv"];
fn parse_encoders(text:&str)->Vec<String>{
 ENCODERS.iter().filter(|name|text.lines().any(|line|line.split_whitespace().nth(1)==Some(**name))).map(|s|s.to_string()).collect()
}
fn parse_audio(text:&str)->Vec<AudioDevice>{
 let mut result:Vec<AudioDevice>=Vec::new();
 let mut pending:Option<usize>=None;
 for line in text.lines(){
  let Some((_,body))=line.split_once("] ")else{continue};
  let body=body.trim();
  if body.ends_with("(audio)")&&body.starts_with('"'){
   if let Some(end)=body.rfind("\" (audio)"){
    let name=body[1..end].to_string();
    if !name.is_empty()&&name.len()<=512{result.push(AudioDevice{id:name.clone(),name});pending=Some(result.len()-1);}
   }
  }else if body.starts_with("Alternative name \""){
   if let (Some(i),Some(alt))=(pending.take(),body.strip_prefix("Alternative name \"").and_then(|v|v.strip_suffix('"'))){
    if alt.len()<=512&&!alt.is_empty()&&!alt.contains(['\0','\r','\n']){result[i].id=alt.to_string();}
   }
  }else{pending=None;}
 }
 let mut unique=Vec::new();for device in result{if !unique.iter().any(|d:&AudioDevice|d.id==device.id){unique.push(device)}}
 unique
}
fn audio_devices()->Result<Vec<AudioDevice>,String>{
 #[cfg(windows)]{
  // DirectShow lists device metadata and normally returns nonzero because
  // listing is not capture. Distinguish a missing/failed input from no device.
  let output=bounded("ffmpeg",&["-hide_banner","-list_devices","true","-f","dshow","-i","dummy"],Duration::from_secs(8))?;
  let text=String::from_utf8_lossy(&output.stderr);
  let devices=parse_audio(&text);
  if devices.is_empty()&&!text.contains("DirectShow")&&!text.contains("[dshow")&&!text.contains("Could not enumerate audio only devices"){
   return Err("DirectShow audio-device listing unavailable; video-only recording remains available.".into())
  }
  Ok(devices)
 }
 #[cfg(not(windows))]{Ok(vec![])}
}
pub fn capabilities()->Capabilities{
 let mut c=Capabilities{available:false,encoders:vec![],audio_devices:vec![],error:None,audio_error:None};
 if !cfg!(windows){c.error=Some("Native capture currently requires Windows 10/11.".into());return c}
 let support=bounded("ffmpeg",&["-hide_banner","-h","filter=gfxcapture"],Duration::from_secs(6))
  .map(|r|{let v=String::from_utf8_lossy(&r.stdout);r.status.success()&&v.contains("display_border")&&v.contains("hwnd")&&v.contains("hmonitor")&&v.contains("resize_mode")});
 match support{
  Err(e)=>{c.error=Some(e);return c},
  Ok(false)=>{c.error=Some("A recent FFmpeg build with the Windows gfxcapture filter is required. Install it, add it to PATH, then restart Haze Studio.".into());return c},
  _=>{}
 }
 match bounded("ffprobe",&["-version"],Duration::from_secs(4)){
  Ok(r) if r.status.success()=>{},
  _=>{c.error=Some("FFprobe is required to validate and open recordings. Add FFprobe to PATH, then restart Haze Studio.".into());return c}
 }
 match bounded("ffmpeg",&["-hide_banner","-encoders"],Duration::from_secs(6)){
  Ok(r) if r.status.success()=>c.encoders=parse_encoders(&String::from_utf8_lossy(&r.stdout)),
  _=>{c.error=Some("Could not enumerate FFmpeg video encoders.".into());return c}
 }
 if c.encoders.is_empty(){c.error=Some("No supported H.264 recording encoder in this FFmpeg build.".into());return c}
 c.available=true;
 match audio_devices(){Ok(v)=>c.audio_devices=v,Err(e)=>c.audio_error=Some(e)}
 c
}
pub fn test_encoder(encoder:&str)->Result<(),String>{
 if !ENCODERS.contains(&encoder){return Err("Unsupported encoder".into())}
 let result=bounded("ffmpeg",&["-hide_banner","-loglevel","error","-f","lavfi","-i","testsrc2=s=320x180:r=30:d=0.25","-vf","format=yuv420p","-c:v",encoder,"-f","null","-"],Duration::from_secs(12))?;
 if result.status.success(){Ok(())}else{
  Err(format!("Encoder test failed: {}","".to_owned()+&String::from_utf8_lossy(&result.stderr).chars().take(1000).collect::<String>()))
 }
}

fn default_resolution()->u32{1080}
#[derive(Clone,Serialize,Deserialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct Options{
 pub id:u64,pub kind:String,pub fps:u32,pub encoder:String,pub mic:String,pub system_audio:String,pub auto_zoom:bool,pub consent:bool,
 #[serde(default)]pub source_name:String,#[serde(default)]pub process_id:u32,
 #[serde(default="default_resolution")]pub resolution:u32,
}
fn validate_options(opt:&Options)->Result<(),String>{
 if !opt.consent{return Err("Explicit recording approval is required".into())}
 if !["monitor","window"].contains(&opt.kind.as_str())||opt.id==0||opt.source_name.trim().is_empty(){return Err("Choose a capture source first.".into())}
 if ![30,60].contains(&opt.fps){return Err("Unsupported capture frame rate".into())}
 if ![0,720,1080,2160].contains(&opt.resolution){return Err("Unsupported capture resolution".into())}
 if !ENCODERS.contains(&opt.encoder.as_str()){return Err("Unsupported encoder".into())}
 if [&opt.mic,&opt.system_audio].iter().any(|d|d.len()>512||d.contains(['\0','\r','\n'])){return Err("Invalid audio device".into())}
 if !opt.mic.is_empty()&&opt.mic==opt.system_audio{return Err("Choose distinct audio devices or disable one track.".into())}
 Ok(())
}
fn dimensions(source:&Source,resolution:u32)->(u32,u32){
 let w=source.width.max(2) as f64;let h=source.height.max(2) as f64;
 let scale=if resolution==0{1.0}else{(resolution as f64/h).min((resolution as f64*16.0/9.0)/w).min(1.0)};
 let even=|v:f64|(((v*scale/2.0).floor()).max(1.0) as u32)*2;
 (even(w),even(h))
}
fn resolve_source(opt:&Options)->Result<Source,String>{
 sources().into_iter().find(|s|s.id==opt.id&&s.kind==opt.kind&&s.name==opt.source_name&&s.process_id==opt.process_id)
  .ok_or("Selected capture source changed or closed. Refresh the source list and choose again.".into())
}
fn validate_devices(opt:&Options)->Result<(),String>{
 if opt.system_audio.is_empty()&&opt.mic.is_empty(){return Ok(())}
 let devices=audio_devices()?;
 for device in [&opt.system_audio,&opt.mic]{if !device.is_empty()&&!devices.iter().any(|d|d.id==*device){return Err("A selected audio device is no longer available. Refresh devices.".into())}}
 Ok(())
}
fn capture_args(input:String,opt:&Options,path:&Path)->Vec<String>{
 let mut a=vec!["-hide_banner".to_string(),"-loglevel".into(),"warning".into(),"-nostats".into(),"-n".into(),"-f".into(),"lavfi".into(),"-i".into(),input];
 let devices=[(&opt.system_audio,"System audio"),(&opt.mic,"Microphone")].into_iter().filter(|(d,_)|!d.is_empty()).collect::<Vec<_>>();
 for (d,_) in &devices{a.extend(["-thread_queue_size".into(),"512".into(),"-f".into(),"dshow".into(),"-i".into(),format!("audio={d}")]);}
 a.extend(["-map".into(),"0:v:0".into()]);
 for i in 0..devices.len(){a.extend(["-map".into(),format!("{}:a:0",i+1)]);}
 a.extend(["-vf".into(),format!("hwdownload,format=bgra,format=yuv420p,fps={}",opt.fps),"-c:v".into(),opt.encoder.clone(),"-g".into(),opt.fps.to_string()]);
 if opt.encoder=="libx264"{a.extend(["-preset".into(),"ultrafast".into(),"-crf".into(),"20".into(),"-threads".into(),"4".into()]);}
 else{a.extend(["-b:v".into(),"14M".into()]);}
 if !devices.is_empty(){
  a.extend(["-c:a".into(),"aac".into(),"-b:a".into(),"160k".into(),"-ar".into(),"48000".into()]);
  for (i,(_,label)) in devices.iter().enumerate(){a.extend([format!("-metadata:s:a:{i}"),format!("title={label}")]);}
 }
 a.extend(["-movflags".into(),"frag_keyframe+empty_moov+default_base_moof".into(),"-frag_duration".into(),"1000000".into(),path_text(path)]);
 a
}

#[derive(Serialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct Status{pub active:bool,pub paused:bool,pub seconds:f64,pub source_name:String,pub zoom_count:usize,pub failed:bool,pub error:Option<String>}
#[cfg(windows)]struct CaptureJob(windows_sys::Win32::Foundation::HANDLE);
#[cfg(windows)]unsafe impl Send for CaptureJob {}
#[cfg(windows)]
impl CaptureJob{
 fn attach(child:&Child)->Result<Self,String>{
  use std::os::windows::io::AsRawHandle;
  use windows_sys::Win32::{Foundation::CloseHandle,System::JobObjects::{CreateJobObjectW,SetInformationJobObject,AssignProcessToJobObject,JobObjectExtendedLimitInformation,JOBOBJECT_EXTENDED_LIMIT_INFORMATION,JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE}};
  unsafe{
   let h=CreateJobObjectW(std::ptr::null(),std::ptr::null());if h.is_null(){return Err("Could not create capture cleanup job".into())}
   let mut info:JOBOBJECT_EXTENDED_LIMIT_INFORMATION=std::mem::zeroed();info.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
   if SetInformationJobObject(h,JobObjectExtendedLimitInformation,&info as *const _ as *const _,std::mem::size_of_val(&info) as u32)==0||AssignProcessToJobObject(h,child.as_raw_handle() as _)==0{
    CloseHandle(h);return Err("Could not guarantee capture stops on app exit".into())
   }Ok(Self(h))
  }
 }
}
#[cfg(windows)]impl Drop for CaptureJob{fn drop(&mut self){unsafe{windows_sys::Win32::Foundation::CloseHandle(self.0);}}}

// Optional zoom sampling uses only left-button transitions inside the selected
// capture source while a segment is active. No typed characters, mouse path,
// global keyboard history, hook, or sampling thread when recording is off.
struct Sampler{stop:Arc<AtomicBool>,pending:Arc<Mutex<Vec<Zoom>>>,thread:Option<thread::JoinHandle<()>>}
impl Sampler{
 fn new(source:Source,start:Instant,offset:f64,budget:usize)->Option<Self>{
  if budget==0{return None}
  let stop=Arc::new(AtomicBool::new(false));let pending=Arc::new(Mutex::new(Vec::new()));let end=stop.clone();let out=pending.clone();
  let worker=thread::Builder::new().name("haze-click-zoom".into()).spawn(move||{
   let mut pressed=false;let mut previous=-100.0;let mut count=0usize;
   while !end.load(Ordering::Acquire)&&count<budget{
    if let Some((x,y))=click_sample(&source,&mut pressed){
     let t=offset+start.elapsed().as_secs_f64();
     if t-previous>0.6{if let Ok(mut points)=out.lock(){points.push(Zoom{start:t,end:t+1.6,x,y,factor:1.35});count+=1;previous=t;}}
    }
    thread::sleep(Duration::from_millis(25));
   }
  }).ok()?;
  Some(Self{stop,pending,thread:Some(worker)})
 }
 fn drain(&mut self,out:&mut Vec<Zoom>){if let Ok(mut p)=self.pending.lock(){out.append(&mut p)}}
 fn finish(mut self,out:&mut Vec<Zoom>){self.stop.store(true,Ordering::Release);if let Some(worker)=self.thread.take(){let _=worker.join();}self.drain(out);}
}
impl Drop for Sampler{fn drop(&mut self){self.stop.store(true,Ordering::Release);if let Some(worker)=self.thread.take(){let _=worker.join();}}}
#[cfg(windows)]fn click_sample(source:&Source,pressed:&mut bool)->Option<(f64,f64)>{
 use windows_sys::Win32::{Foundation::{POINT,RECT},UI::{Input::KeyboardAndMouse::GetAsyncKeyState,WindowsAndMessaging::{GetCursorPos,GetWindowRect,GetForegroundWindow,GetAncestor,GA_ROOT}}};
 unsafe{
  let down=(GetAsyncKeyState(1) as u16 & 0x8000)!=0;let clicked=down&&!*pressed;*pressed=down;if !clicked{return None}
  let mut p:POINT=std::mem::zeroed();if GetCursorPos(&mut p)==0{return None}
  let(mut x,mut y,mut w,mut h)=(source.x,source.y,source.width,source.height);
  if source.kind=="window"{
   let hwnd=source.id as usize as *mut _;
   // A foreground click in another app overlapping the captured window is
   // not a click in the capture content.
   if GetAncestor(GetForegroundWindow(),GA_ROOT)!=hwnd{return None}
   let mut r:RECT=std::mem::zeroed();if GetWindowRect(hwnd,&mut r)==0{return None}
   x=r.left;y=r.top;w=r.right-r.left;h=r.bottom-r.top;
  }
  if w>0&&h>0&&p.x>=x&&p.x<x+w&&p.y>=y&&p.y<y+h{
   Some(((p.x-x) as f64/w as f64,(p.y-y) as f64/h as f64))
  }else{None}
 }
}
#[cfg(not(windows))]fn click_sample(_: &Source,_:&mut bool)->Option<(f64,f64)>{None}

pub struct Session {
 #[cfg(windows)]job:Option<CaptureJob>,
 pub project:Project,source:Source,options:Options,target:(u32,u32),
 child:Option<Child>,segment:Option<PathBuf>,log:Option<PathBuf>,started:Option<Instant>,elapsed:f64,
 failed_clock:Option<f64>,error:Option<String>,sampler:Option<Sampler>,
}

fn stop_child(mut child:Child)->Result<(),String>{
 if let Some(mut input)=child.stdin.take(){let _=input.write_all(b"q\n");}
 let deadline=Instant::now()+Duration::from_secs(8);
 loop{match child.try_wait(){
  Ok(Some(_))=>return Ok(()),
  Ok(None) if Instant::now()<deadline=>thread::sleep(Duration::from_millis(50)),
  Ok(None)=>{let _=child.kill();let _=child.wait();return Ok(())},
  Err(e)=>{let _=child.kill();let _=child.wait();return Err(e.to_string())}
 }}
}
fn log_tail(path:Option<&Path>)->String{
 if let Some(path)=path{if let Ok(bytes)=fs::read(path){return String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(1800)..]).trim().to_string()}}
 String::new()
}
impl Session{
 pub fn create(root:&Path,opt:Options)->Result<Self,String>{
  validate_options(&opt)?;
  let source=resolve_source(&opt)?;
  validate_devices(&opt)?;
  let target=dimensions(&source,opt.resolution);
  let p=Project::create(root,format!("Recording {}",id()))?;
  let mut s=Self{#[cfg(windows)]job:None,project:p,source,options:opt,target,child:None,segment:None,log:None,started:None,elapsed:0.0,failed_clock:None,error:None,sampler:None};
  let result=s.start();if let Err(e)=result{return Err(format!("{e}\nRecovery data: {}",s.project.folder))}
  Ok(s)
 }
 pub fn start(&mut self)->Result<(),String>{
  if self.child.is_some(){return Err("Recording already has an active segment".into())}
  let source=sources().into_iter().find(|s|s.id==self.source.id&&s.kind==self.source.kind&&s.process_id==self.source.process_id).ok_or("Capture source closed; stop to save existing segments.")?;
  // Keep the original frame size across pauses (source resizing is letterboxed
  // by graphics capture), so all segments have compatible encoders/geometry.
  self.source=source;
  validate_devices(&self.options)?;
  let path=self.project.dir().join(format!("segment-{}.mp4",id()));
  let log_path=self.project.dir().join(format!("capture-{}.log",id()));
  let log=fs::File::create(&log_path).map_err(|e|e.to_string())?;
  let input=format!("gfxcapture={}={}:capture_cursor=1:display_border=1:max_framerate={}:width={}:height={}:resize_mode=scale_aspect",
   if self.source.kind=="monitor"{"hmonitor"}else{"hwnd"},self.source.id,self.options.fps,self.target.0,self.target.1);
  let args=capture_args(input,&self.options,&path);
  // Persist the recovery path before starting any recorder, even if it dies
  // during initialization.
  self.project.segments.push(path_text(&path));self.project.save()?;
  self.log=Some(log_path);
  let started=Instant::now();
  let mut child=command("ffmpeg").args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::from(log)).spawn()
   .map_err(|e|format!("FFmpeg could not start: {e}"))?;
  #[cfg(windows)]match CaptureJob::attach(&child){
   Ok(job)=>self.job=Some(job),
   Err(err)=>{let _=child.kill();let _=child.wait();return Err(err)}
  }
  // FFmpeg can spawn successfully but fail to open the selected window/audio
  // device or hardware encoder. A first written fragment is required.
  let deadline=Instant::now()+Duration::from_secs(10);
  let ready=loop{
   match child.try_wait(){
    Ok(Some(_))=>break false,
    Err(_)=>break false,
    Ok(None)=>{
     if fs::metadata(&path).map(|m|m.len()>1024).unwrap_or(false){break true}
     if Instant::now()>=deadline{break false}
     thread::sleep(Duration::from_millis(80));
    }
   }
  };
  if !ready{
   let _=child.kill();let _=child.wait();
   #[cfg(windows)]{self.job=None;}
   let detail=log_tail(self.log.as_deref());
   return Err(format!("Could not start recording. Keep the chosen window visible, check audio devices, or try CPU encoding. {detail}"))
  }
  self.child=Some(child);self.segment=Some(path);self.started=Some(started);self.failed_clock=None;self.error=None;
  if self.options.auto_zoom{
   self.sampler=Sampler::new(self.source.clone(),started,self.elapsed,100usize.saturating_sub(self.project.zooms.len()));
  }
  Ok(())
 }
 fn finish_sampler(&mut self){if let Some(s)=self.sampler.take(){s.finish(&mut self.project.zooms);}}
 pub fn status(&mut self)->Status{
  let active=matches!(self.child.as_mut().map(|p|p.try_wait()),Some(Ok(None)));
  let failed=self.child.is_some()&&!active;
  if failed&&self.failed_clock.is_none(){
   self.failed_clock=Some(self.elapsed+self.started.take().map(|s|s.elapsed().as_secs_f64()).unwrap_or(0.0));
   self.finish_sampler();let detail=log_tail(self.log.as_deref());
   self.error=Some(format!("Capture ended. Stop to retain recoverable footage. {detail}"));
  }
  if let Some(s)=self.sampler.as_mut(){s.drain(&mut self.project.zooms);}
  let elapsed=self.failed_clock.unwrap_or_else(||self.elapsed+self.started.map(|s|s.elapsed().as_secs_f64()).unwrap_or(0.0));
  Status{active,paused:self.child.is_none(),failed,seconds:elapsed,source_name:self.source.name.clone(),zoom_count:self.project.zooms.len(),error:self.error.clone()}
 }
 pub fn pause(&mut self)->Result<(),String>{
  self.finish_sampler();
  if let Some(child)=self.child.take(){
   self.started=None;self.failed_clock=None;
   let stopping=stop_child(child);
   #[cfg(windows)]{self.job=None;}
   let mut result=stopping;
   let from=self.elapsed;
   if let Some(seg)=self.segment.take(){
    match probe(&seg){
     Ok(m)=>{self.elapsed+=m.duration;self.project.media=m;self.project.media.duration=self.elapsed;self.project.trim_end=self.elapsed;}
     Err(e)=>{self.error=Some(format!("Segment preserved. No playable capture: {e}"));result=Err(self.error.clone().unwrap());}
    }
   }
   // Snap click zoom bounds to playable video, not wall-clock pause or init delay.
   self.project.zooms.retain(|z|z.start<self.elapsed&&z.end>z.start);
   for z in &mut self.project.zooms{if z.start>=from{z.end=z.end.min(self.elapsed);}}
   self.project.save()?;result?;
  }
  Ok(())
 }
 pub fn cancel(mut self)->Result<String,String>{
  // Cancelling never deletes recordings or user data. Keep a project that
  // can be opened later instead of opening the editor automatically.
  let _=self.pause();self.project.save()?;Ok(self.project.folder.clone())
 }
 pub fn finish(mut self)->Result<Project,String>{
  let pause_error=self.pause().err();
  let segments=self.project.segments.iter().filter_map(|s|probe(Path::new(s)).ok().map(|m|(s.clone(),m))).collect::<Vec<_>>();
  if segments.is_empty(){return Err(format!("No playable segments. Recovery data: {}",self.project.folder))}
  if segments.len()==1{self.project.source=segments[0].0.clone();}
  else{
   let first=&segments[0].1;
   if segments.iter().any(|(_,m)|m.width!=first.width||m.height!=first.height||m.audio_tracks!=first.audio_tracks){
    return Err(format!("Segments have incompatible video or audio layouts. Original segments preserved: {}",self.project.folder))
   }
   let list=self.project.dir().join("segments.txt");
   let lines=segments.iter().map(|(s,_)|format!("file '{}'",Path::new(s).file_name().and_then(|n|n.to_str()).unwrap_or("invalid"))).collect::<Vec<_>>().join("\n");
   fs::write(&list,lines).map_err(|e|e.to_string())?;
   let dest=self.project.dir().join("recording.mp4");
   run("ffmpeg",&vec!["-hide_banner".into(),"-loglevel".into(),"error".into(),"-n".into(),"-f".into(),"concat".into(),"-safe".into(),"1".into(),"-i".into(),path_text(&list),"-map".into(),"0".into(),"-c".into(),"copy".into(),path_text(&dest)])
    .map_err(|e|format!("Could not join segments. Original recordings preserved in {}: {e}",self.project.folder))?;
   self.project.source=path_text(&dest);
  }
  self.project.media=probe(Path::new(&self.project.source))?;
  self.project.trim_end=self.project.media.duration;
  self.project.zooms.retain(|z|z.start<self.project.media.duration);
  for z in &mut self.project.zooms{z.end=z.end.min(self.project.media.duration);}
  // Persist the playable source before generating the editor's proxy.
  self.project.save()?;
  proxy(&mut self.project).map_err(|e|format!("Recording saved but preview generation failed. Open its project to retry: {}\n{e}",self.project.folder))?;
  if let Some(e)=pause_error{eprintln!("{e}");}
  Ok(self.project.clone())
 }
}
impl Drop for Session{fn drop(&mut self){self.finish_sampler();if let Some(mut c)=self.child.take(){let _=c.kill();let _=c.wait();}}}

#[cfg(test)]mod tests{
 use super::*;
 fn source()->Source{Source{id:1,kind:"window".into(),name:"Fixture".into(),x:0,y:0,width:1921,height:1081,process_id:42}}
 fn opt()->Options{Options{id:1,kind:"window".into(),fps:30,encoder:"libx264".into(),mic:String::new(),system_audio:String::new(),auto_zoom:false,consent:true,source_name:"Fixture".into(),process_id:42,resolution:1080}}
 #[test]fn capture_validation(){
  let mut o=opt();assert!(validate_options(&o).is_ok());o.consent=false;assert!(validate_options(&o).is_err());
  o.consent=true;o.source_name.clear();assert!(validate_options(&o).is_err());o.source_name="Fixture".into();o.fps=120;assert!(validate_options(&o).is_err());
  o.fps=60;o.mic="Mic".into();o.system_audio="Mic".into();assert!(validate_options(&o).is_err());
  assert_eq!(dimensions(&source(),1080),(1918,1080));assert_eq!(dimensions(&source(),720),(1278,720));
 }
 #[test]fn device_and_encoder_parse(){
  let t="[dshow @ x] \"Cam\" (video)\n[dshow @ x]   Alternative name \"camid\"\n[dshow @ x] \"Test Mic\" (audio)\n[dshow @ x]   Alternative name \"audio-id-1\"\n[dshow @ x] \"Other audio\" (audio)\n[dshow @ x]   Alternative name \"audio-id-2\"\n";
  assert_eq!(parse_audio(t),vec![AudioDevice{id:"audio-id-1".into(),name:"Test Mic".into()},AudioDevice{id:"audio-id-2".into(),name:"Other audio".into()}]);
  assert_eq!(parse_encoders(" V....D libx264 H264\n V....D h264_nvenc H264"),vec!["libx264","h264_nvenc"]);
 }
 #[test]fn separate_audio_mapping(){
  let mut o=opt();o.system_audio="Loopback".into();o.mic="Mic".into();
  let a=capture_args("gfxcapture=hwnd=1".into(),&o,Path::new("safe.mp4"));assert!(a.iter().any(|s|s=="1:a:0"));assert!(a.iter().any(|s|s=="2:a:0"));assert!(a.iter().any(|s|s=="title=Microphone"));
 }
 #[test]fn software_encoder_fixture(){if command("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok(){test_encoder("libx264").unwrap();}}

 // Explicit, opt-in QA; select only exact HWND/PID created by this test.
 #[cfg(windows)]
 #[test]
 #[ignore = "opens a synthetic WPF window; run explicitly"]
 fn live_synthetic_window_capture(){
  struct OwnedChild(Child);
  impl Drop for OwnedChild{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
  let title=format!("Haze Studio QA synthetic {}",id());
  let root=std::env::temp_dir().join(format!("hazestudio-live-{}",id()));
  fs::create_dir_all(&root).unwrap();
  let script=format!(r#"Add-Type -AssemblyName PresentationFramework;
$w=New-Object Windows.Window;$w.Title='{}';$w.Width=480;$w.Height=300;$w.ShowActivated=$false;$w.WindowStartupLocation='CenterScreen';
$g=New-Object Windows.Controls.Grid;$g.Background=[Windows.Media.Brushes]::DodgerBlue;
$t=New-Object Windows.Controls.TextBlock;$t.Text='GENERATED HAZE QA WINDOW';$t.Foreground=[Windows.Media.Brushes]::White;$t.FontSize=22;$t.HorizontalAlignment='Center';$t.VerticalAlignment='Center';[void]$g.Children.Add($t);$w.Content=$g;
$clock=New-Object Windows.Threading.DispatcherTimer;$clock.Interval=[TimeSpan]::FromMilliseconds(100);
$clock.Add_Tick({{if($g.Background -eq [Windows.Media.Brushes]::DodgerBlue){{$g.Background=[Windows.Media.Brushes]::OrangeRed}}else{{$g.Background=[Windows.Media.Brushes]::DodgerBlue}}}});$clock.Start();[void]$w.ShowDialog();$clock.Stop()"#,title);
  let popup=OwnedChild(command("powershell.exe").args(["-NoLogo","-NoProfile","-NonInteractive","-STA","-Command",&script]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("Launch own synthetic QA window"));
  let deadline=Instant::now()+Duration::from_secs(12);
  let chosen=loop{
   if let Some(s)=sources().into_iter().find(|s|s.kind=="window"&&s.name==title&&s.process_id==popup.0.id()){break s;}
   assert!(Instant::now()<deadline,"Own synthetic QA window not found; no capture was performed");
   thread::sleep(Duration::from_millis(100));
  };
  let o=Options{id:chosen.id,kind:chosen.kind.clone(),fps:30,encoder:"libx264".into(),mic:String::new(),system_audio:String::new(),auto_zoom:false,consent:true,source_name:chosen.name.clone(),process_id:chosen.process_id,resolution:720};
  println!("Capturing only self-created synthetic window, pid={} hwnd={}",chosen.process_id,chosen.id);
  let mut recording=Session::create(&root,o).unwrap();
  assert!(recording.status().active);thread::sleep(Duration::from_millis(1200));
  recording.pause().unwrap();let paused=recording.status();assert!(paused.paused&&!paused.active);assert!(paused.seconds>0.5);
  thread::sleep(Duration::from_millis(160));assert!((recording.status().seconds-paused.seconds).abs()<0.01);
  recording.start().unwrap();assert!(recording.status().active);thread::sleep(Duration::from_millis(1200));
  let p=recording.finish().unwrap();
  assert_eq!(p.segments.len(),2);assert!(p.media.duration>1.0);assert_eq!(p.media.audio_tracks,0);assert!(Path::new(&p.proxy).is_file());
  for file in &p.segments{let m=probe(Path::new(file)).unwrap();assert_eq!((m.width,m.height),(p.media.width,p.media.height));assert_eq!(m.audio_tracks,0)}
  // Verify the exact generated colour surface, not some unrelated source.
  let frame=run("ffmpeg",&vec!["-v".into(),"error".into(),"-ss".into(),"0.4".into(),"-i".into(),p.source.clone(),"-frames:v".into(),"1".into(),"-vf".into(),"scale=160:96".into(),"-pix_fmt".into(),"rgb24".into(),"-f".into(),"rawvideo".into(),"pipe:1".into()]).unwrap();
  assert_eq!(frame.len(),160*96*3);let coloured=frame.chunks_exact(3).filter(|x|(x[2]>150&&x[2] as i32-x[0] as i32>50)||(x[0]>150&&x[0] as i32-x[2] as i32>70)).count();
  assert!(coloured>160*96/3,"Expected generated QA colour surface; got {} coloured pixels",coloured);
  println!("PASS synthetic HWND: two {}x{} playable segments, {}s merged source, editor proxy, no audio",p.media.width,p.media.height,p.media.duration);
  drop(popup);println!("Synthetic-only QA artifact folder: {}",path_text(&root));
 }
 #[test]fn multi_audio_synthetic_mux(){
  let root=std::env::temp_dir().join(format!("hazestudio-audio-fixture-{}",id()));fs::create_dir_all(&root).unwrap();
  for i in 0..2{
   let path=root.join(format!("segment-{i}.mp4"));
   let args=["-hide_banner","-loglevel","error","-n","-f","lavfi","-i","testsrc2=s=320x180:r=30:d=1","-f","lavfi","-i","sine=frequency=440:duration=1","-f","lavfi","-i","sine=frequency=880:duration=1","-map","0:v:0","-map","1:a:0","-map","2:a:0","-c:v","libx264","-preset","ultrafast","-g","30","-c:a","aac","-ar","48000","-movflags","frag_keyframe+empty_moov+default_base_moof","-frag_duration","1000000"];
   let mut args=args.iter().map(|s|s.to_string()).collect::<Vec<_>>();args.push(path_text(&path));run("ffmpeg",&args).unwrap();
   assert_eq!(probe(&path).unwrap().audio_tracks,2);
  }
  let list=root.join("segments.txt");fs::write(&list,"file 'segment-0.mp4'\nfile 'segment-1.mp4'\n").unwrap();
  let dest=root.join("joined.mp4");
  let args=vec!["-v".into(),"error".into(),"-n".into(),"-f".into(),"concat".into(),"-safe".into(),"1".into(),"-i".into(),path_text(&list),"-map".into(),"0".into(),"-c".into(),"copy".into(),path_text(&dest)];
  run("ffmpeg",&args).unwrap();let joined=probe(&dest).unwrap();assert_eq!(joined.audio_tracks,2);assert!(joined.duration>1.9);
 }
}

