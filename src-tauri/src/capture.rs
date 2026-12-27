use crate::{engine::{command,probe,run,proxy},model::*};
use serde::{Deserialize,Serialize};
use std::{fs,io::Write,path::{Path,PathBuf},process::{Child,Stdio},time::{Instant,Duration}};
#[derive(Clone,Serialize,Deserialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct Source {pub id:u64,pub kind:String,pub name:String,pub x:i32,pub y:i32,pub width:i32,pub height:i32}
#[cfg(windows)]
pub fn sources()->Vec<Source>{
 use windows_sys::Win32::{Foundation::{BOOL,HWND,LPARAM,RECT},Graphics::Gdi::{EnumDisplayMonitors,HDC,HMONITOR},UI::WindowsAndMessaging::{EnumWindows,IsWindowVisible,GetWindowTextW,GetWindowRect,GetWindowThreadProcessId}};
 unsafe extern "system" fn monitor(h:HMONITOR,_dc:HDC,r:*mut RECT,arg:LPARAM)->BOOL{if !r.is_null(){let list=&mut *(arg as *mut Vec<Source>);let r=&*r;list.push(Source{id:h as usize as u64,kind:"monitor".into(),name:format!("Display {} · {} × {}",list.len()+1,r.right-r.left,r.bottom-r.top),x:r.left,y:r.top,width:r.right-r.left,height:r.bottom-r.top});}1}
 unsafe extern "system" fn window(h:HWND,arg:LPARAM)->BOOL{if IsWindowVisible(h)==0{return 1}let mut pid=0;GetWindowThreadProcessId(h,&mut pid);if pid==std::process::id(){return 1}let mut r:RECT=std::mem::zeroed();if GetWindowRect(h,&mut r)==0||r.right-r.left<200||r.bottom-r.top<140{return 1}let mut name=[0u16;512];let len=GetWindowTextW(h,name.as_mut_ptr(),name.len() as i32);if len>0{let list=&mut *(arg as *mut Vec<Source>);list.push(Source{id:h as usize as u64,kind:"window".into(),name:String::from_utf16_lossy(&name[..len as usize]),x:r.left,y:r.top,width:r.right-r.left,height:r.bottom-r.top});}1}
 let mut list=Vec::<Source>::new();unsafe{let arg=&mut list as *mut _ as LPARAM;EnumDisplayMonitors(std::ptr::null_mut(),std::ptr::null(),Some(monitor),arg);EnumWindows(Some(window),arg);}list
}
#[cfg(not(windows))]pub fn sources()->Vec<Source>{vec![]}
#[derive(Clone,Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Options{pub id:u64,pub kind:String,pub fps:u32,pub encoder:String,pub mic:String,pub system_audio:String,pub auto_zoom:bool,pub consent:bool}
#[derive(Serialize)]#[serde(rename_all="camelCase")]
pub struct Status{pub active:bool,pub paused:bool,pub seconds:f64,pub source_name:String,pub zoom_count:usize,pub failed:bool}
#[cfg(windows)]struct CaptureJob(windows_sys::Win32::Foundation::HANDLE);
#[cfg(windows)] unsafe impl Send for CaptureJob {}
#[cfg(windows)] impl CaptureJob{fn attach(child:&Child)->Result<Self,String>{use std::os::windows::io::AsRawHandle;use windows_sys::Win32::{Foundation::CloseHandle,System::JobObjects::{CreateJobObjectW,SetInformationJobObject,AssignProcessToJobObject,JobObjectExtendedLimitInformation,JOBOBJECT_EXTENDED_LIMIT_INFORMATION,JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE}};unsafe{let h=CreateJobObjectW(std::ptr::null(),std::ptr::null());if h.is_null(){return Err("Could not create capture cleanup job".into())}let mut info:JOBOBJECT_EXTENDED_LIMIT_INFORMATION=std::mem::zeroed();info.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;if SetInformationJobObject(h,JobObjectExtendedLimitInformation,&info as *const _ as *const _,std::mem::size_of_val(&info) as u32)==0||AssignProcessToJobObject(h,child.as_raw_handle() as _)==0{CloseHandle(h);return Err("Could not guarantee capture stops on app exit".into())}Ok(Self(h))}}}
#[cfg(windows)] impl Drop for CaptureJob{fn drop(&mut self){unsafe{windows_sys::Win32::Foundation::CloseHandle(self.0);}}}
pub struct Session{#[cfg(windows)]job:Option<CaptureJob>,pub project:Project,source:Source,options:Options,child:Option<Child>,segment:Option<PathBuf>,started:Option<Instant>,elapsed:f64,pressed:bool}
impl Session{
 pub fn create(root:&Path,opt:Options)->Result<Self,String>{
   if !opt.consent{return Err("Explicit recording approval is required".into())}
   let source=sources().into_iter().find(|s|s.id==opt.id&&s.kind==opt.kind).ok_or("Selected capture source is no longer available")?;
   if !["libx264","h264_nvenc","h264_amf","h264_qsv"].contains(&opt.encoder.as_str()){return Err("Unsupported encoder".into())}
   let p=Project::create(root,format!("Recording {}",id()))?;
   let mut s=Self{#[cfg(windows)]job:None,project:p,source,options:opt,child:None,segment:None,started:None,elapsed:0.0,pressed:false};s.start()?;Ok(s)
 }
 pub fn start(&mut self)->Result<(),String>{if self.child.is_some(){return Err("Recording already has an active segment".into())}
 let source=sources().into_iter().find(|s|s.id==self.source.id&&s.kind==self.source.kind).ok_or("Capture source closed")?;
 self.source=source;
 let fps=if self.options.fps==30{30}else{60};let path=self.project.dir().join(format!("segment-{}.mp4",id()));let log=self.project.dir().join(format!("capture-{}.log",id()));let log=fs::File::create(log).map_err(|e|e.to_string())?;
 let input=format!("gfxcapture={}={}:capture_cursor=1:display_border=1:max_framerate={fps}:width=-2:height=-2",if self.source.kind=="monitor"{"hmonitor"}else{"hwnd"},self.source.id);
 let mut a=vec!["-hide_banner".to_string(),"-loglevel".into(),"warning".into(),"-nostats".into(),"-n".into(),"-f".into(),"lavfi".into(),"-i".into(),input];
 let mut devices=vec![];for d in [&self.options.system_audio,&self.options.mic]{if !d.trim().is_empty()&&d.len()<=256&&!devices.contains(d){devices.push(d.clone());}}
 for d in &devices{a.extend(["-thread_queue_size".into(),"512".into(),"-f".into(),"dshow".into(),"-i".into(),format!("audio={d}")]);}
 a.extend(["-map".into(),"0:v:0".into()]);for i in 0..devices.len(){a.extend(["-map".into(),format!("{}:a:0",i+1)]);}
 a.extend(["-vf".into(),format!("hwdownload,format=bgra,format=yuv420p,fps={fps}"),"-c:v".into(),self.options.encoder.clone(),"-g".into(),fps.to_string()]);if self.options.encoder=="libx264"{a.extend(["-preset".into(),"ultrafast".into(),"-crf".into(),"20".into()]);}else{a.extend(["-b:v".into(),"14M".into()]);}if !devices.is_empty(){a.extend(["-c:a".into(),"aac".into(),"-b:a".into(),"160k".into()]);}
 a.extend(["-movflags".into(),"frag_keyframe+empty_moov+default_base_moof".into(),"-frag_duration".into(),"1000000".into(),path_text(&path)]);
 let mut child=command("ffmpeg").args(&a).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::from(log)).spawn().map_err(|e|e.to_string())?;
 #[cfg(windows)]{match CaptureJob::attach(&child){Ok(job)=>self.job=Some(job),Err(err)=>{let _=child.kill();let _=child.wait();return Err(err)}}}
 self.child=Some(child);self.segment=Some(path.clone());self.started=Some(Instant::now());self.project.segments.push(path_text(&path));self.project.save()?;self.pressed=false;Ok(())
 }
 pub fn status(&mut self)->Status{let active=self.child.as_mut().map(|p|p.try_wait().ok().flatten().is_none()).unwrap_or(false);let elapsed=self.elapsed+self.started.map(|s|s.elapsed().as_secs_f64()).unwrap_or(0.0);
 if active&&self.options.auto_zoom{self.click_sample(elapsed)}
 Status{active,paused:self.child.is_none(),failed:self.child.is_some()&&!active,seconds:elapsed,source_name:self.source.name.clone(),zoom_count:self.project.zooms.len()}
 }
 #[cfg(windows)]
 fn click_sample(&mut self,t:f64){
  use windows_sys::Win32::{Foundation::{POINT,RECT},UI::{Input::KeyboardAndMouse::GetAsyncKeyState,WindowsAndMessaging::{GetCursorPos,GetWindowRect}}};
  // Left-button transitions only, never typed characters or global keyboard logs.
  unsafe{let down=(GetAsyncKeyState(1) as u16 & 0x8000)!=0;if down&&!self.pressed{let mut point:POINT=std::mem::zeroed();if GetCursorPos(&mut point)!=0{let(mut x,mut y,mut w,mut h)=(self.source.x,self.source.y,self.source.width,self.source.height);if self.source.kind=="window"{let mut r:RECT=std::mem::zeroed();if GetWindowRect(self.source.id as usize as *mut _,&mut r)!=0{x=r.left;y=r.top;w=r.right-r.left;h=r.bottom-r.top;}}
  if w>0&&h>0&&point.x>=x&&point.x<x+w&&point.y>=y&&point.y<y+h&&self.project.zooms.last().is_none_or(|a|t-a.start>0.6){self.project.zooms.push(Zoom{start:t,end:t+1.6,x:(point.x-x) as f64/w as f64,y:(point.y-y) as f64/h as f64,factor:1.35});}}}self.pressed=down;}
 }
 #[cfg(not(windows))]fn click_sample(&mut self,_:f64){}
 pub fn pause(&mut self)->Result<(),String>{if let Some(mut c)=self.child.take(){self.started=None;if let Some(mut sin)=c.stdin.take(){let _=sin.write_all(b"q\n");}let deadline=Instant::now()+Duration::from_secs(8);while c.try_wait().map_err(|e|e.to_string())?.is_none(){if Instant::now()>=deadline{let _=c.kill();let _=c.wait();break}std::thread::sleep(Duration::from_millis(75));}if let Some(seg)=self.segment.take(){match probe(&seg){Ok(m)=>{self.elapsed+=m.duration;self.project.media=m;self.project.media.duration=self.elapsed;self.project.trim_end=self.elapsed;},Err(e)=>{self.project.save()?;return Err(format!("Segment preserved. No playable capture: {e}"));}}}#[cfg(windows)]{self.job=None;}self.project.save()?;}Ok(())}
 pub fn finish(mut self)->Result<Project,String>{self.pause()?;let segments=self.project.segments.iter().filter(|s|probe(Path::new(s)).is_ok()).cloned().collect::<Vec<_>>();if segments.is_empty(){return Err("No playable segments. Project folder preserves recovery data.".into())}if segments.len()==1{self.project.source=segments[0].clone();}else{let list=self.project.dir().join("segments.txt");let lines=segments.iter().map(|s|format!("file '{}'",Path::new(s).file_name().and_then(|n|n.to_str()).unwrap_or("invalid"))).collect::<Vec<_>>().join("\n");fs::write(&list,lines).map_err(|e|e.to_string())?;let dest=self.project.dir().join("recording.mp4");run("ffmpeg",&vec!["-hide_banner".into(),"-loglevel".into(),"error".into(),"-n".into(),"-f".into(),"concat".into(),"-safe".into(),"0".into(),"-i".into(),path_text(&list),"-map".into(),"0".into(),"-c".into(),"copy".into(),path_text(&dest)])?;self.project.source=path_text(&dest);}proxy(&mut self.project)?;Ok(self.project.clone())}
}
impl Drop for Session{fn drop(&mut self){if let Some(mut c)=self.child.take(){let _=c.kill();let _=c.wait();}}}
