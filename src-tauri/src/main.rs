#![cfg_attr(not(debug_assertions),windows_subsystem = "windows")]
mod model;mod engine;mod capture;mod extras;
use model::*;
use std::{path::{Path,PathBuf},sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}},fs};
use tauri::{Manager,AppHandle,State};
use tauri_plugin_dialog::DialogExt;
#[derive(Default)]struct Runtime{session:Arc<Mutex<Option<capture::Session>>>,finalizing:Arc<AtomicBool>}
struct FinalizingGuard(Arc<AtomicBool>);
impl Drop for FinalizingGuard{fn drop(&mut self){self.0.store(false,Ordering::Release);}}
fn root(app:&AppHandle)->Result<PathBuf,String>{let p=app.path().video_dir().map_err(|e|e.to_string())?.join("Haze Studio");fs::create_dir_all(&p).map_err(|e|e.to_string())?;Ok(p)}
fn validate(app:&AppHandle,p:&Project)->Result<(),String>{let r=root(app)?.canonicalize().map_err(|e|e.to_string())?;let f=p.dir().canonicalize().map_err(|e|e.to_string())?;let legacy=app.path().video_dir().ok().and_then(|v|v.join("Haze Capture").canonicalize().ok());if !f.starts_with(&r)&&!legacy.is_some_and(|old|f.starts_with(old)){return Err("Project must be inside Videos/Haze Studio or the legacy Haze Capture directory".into())}Ok(())}
#[tauri::command]fn list_sources()->Vec<capture::Source>{capture::sources()}
#[tauri::command]async fn capture_capabilities()->Result<capture::Capabilities,String>{tauri::async_runtime::spawn_blocking(capture::capabilities).await.map_err(|e|e.to_string())}
#[tauri::command]async fn test_capture_encoder(encoder:String)->Result<(),String>{tauri::async_runtime::spawn_blocking(move||capture::test_encoder(&encoder)).await.map_err(|e|e.to_string())?}
#[tauri::command]fn tool_check()->Result<String,String>{let v=engine::run("ffmpeg",&["-version".into()])?;Ok(String::from_utf8_lossy(&v).lines().next().unwrap_or("FFmpeg ready").into())}
#[tauri::command]async fn import_video(app:AppHandle)->Result<Option<Project>,String>{tauri::async_runtime::spawn_blocking(move||{let Some(file)=app.dialog().file().add_filter("Video", &["mp4","mkv","mov","webm","avi"]).blocking_pick_file() else{return Ok(None)};let path=file.into_path().map_err(|e|e.to_string())?;let mut p=Project::create(&root(&app)?,path.file_stem().and_then(|s|s.to_str()).unwrap_or("Imported video").into())?;p.source=path_text(&path);engine::proxy(&mut p)?;Ok(Some(p))}).await.map_err(|e|e.to_string())?}
#[tauri::command]async fn open_project(app:AppHandle)->Result<Option<Project>,String>{tauri::async_runtime::spawn_blocking(move||{let Some(file)=app.dialog().file().set_directory(root(&app)?).add_filter("Haze Studio project",&["json"]).blocking_pick_file()else{return Ok(None)};let path=file.into_path().map_err(|e|e.to_string())?;let mut p:Project=serde_json::from_slice(&fs::read(&path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;if p.schema!=1{return Err("Unsupported project file".into())}p.folder=path_text(path.parent().ok_or("Invalid project path")?);validate(&app,&p)?;if !Path::new(&p.source).is_file(){let candidate=p.segments.iter().rev().find(|s|engine::probe(Path::new(s)).is_ok()).cloned().ok_or("No recoverable segment found")?;p.source=candidate;engine::proxy(&mut p)?;}else if !Path::new(&p.proxy).is_file(){let old=p.trim_end;engine::proxy(&mut p)?;p.trim_end=old.min(p.media.duration);p.save()?;}Ok(Some(p))}).await.map_err(|e|e.to_string())?}
#[tauri::command]fn save_project(app:AppHandle,project:Project)->Result<(),String>{validate(&app,&project)?;project.save()}
#[tauri::command]async fn export_project(app:AppHandle,project:Project)->Result<Option<String>,String>{tauri::async_runtime::spawn_blocking(move||{validate(&app,&project)?;let ext=if project.style.format=="gif"{"gif"}else{"mp4"};let Some(file)=app.dialog().file().set_file_name(format!("{}-Haze.{ext}",project.title)).add_filter("Export",&[ext]).blocking_save_file()else{return Ok(None)};let path=file.into_path().map_err(|e|e.to_string())?;project.save()?;engine::export(&project,&path)?;Ok(Some(path_text(&path)))}).await.map_err(|e|e.to_string())?}
#[tauri::command]async fn choose_background(app:AppHandle,project:Project)->Result<Option<String>,String>{tauri::async_runtime::spawn_blocking(move||{validate(&app,&project)?;let Some(f)=app.dialog().file().add_filter("Images",&["png","jpg","jpeg","webp","bmp"]).blocking_pick_file()else{return Ok(None)};let source=f.into_path().map_err(|e|e.to_string())?;let ext=source.extension().and_then(|e|e.to_str()).unwrap_or("png");if !["png","jpg","jpeg","webp","bmp"].contains(&ext.to_lowercase().as_str()){return Err("Unsupported image type".into())}let out=project.dir().join(format!("background-{}.{ext}",id()));fs::copy(source,&out).map_err(|e|e.to_string())?;Ok(Some(path_text(&out)))}).await.map_err(|e|e.to_string())?}
#[tauri::command]async fn thumbs(app:AppHandle,project:Project)->Result<Vec<String>,String>{tauri::async_runtime::spawn_blocking(move||{validate(&app,&project)?;let n=10;let cache=project.dir().join("filmstrip.json");let source=if Path::new(&project.proxy).is_file(){project.proxy.clone()}else{project.source.clone()};let meta=fs::metadata(&source).map_err(|e|e.to_string())?;let stamp=meta.modified().ok().and_then(|v|v.duration_since(std::time::UNIX_EPOCH).ok()).map(|v|v.as_millis() as u64).unwrap_or(0);let key=format!("{source}|{}|{stamp}|{}",meta.len(),project.media.duration);
if let Ok(bytes)=fs::read(&cache){if let Ok(value)=serde_json::from_slice::<serde_json::Value>(&bytes){if value["key"].as_str()==Some(&key){if let Some(frames)=value["frames"].as_array(){if frames.len()==n&&frames.iter().all(|v|v.as_str().is_some_and(|s|s.starts_with("data:image/jpeg;base64,")&&s.len()<262144)){return Ok(frames.iter().map(|v|v.as_str().unwrap_or("").to_string()).collect())}}}}}
let mut v=vec![];for i in 0..n{let t=project.media.duration*i as f64/n as f64;v.push(engine::thumbnail(&source,t)?);}let _=fs::write(cache,serde_json::to_vec(&serde_json::json!({"key":key,"frames":v})).map_err(|e|e.to_string())?);Ok(v)}).await.map_err(|e|e.to_string())?}
#[tauri::command]async fn analyze_audio(app:AppHandle,project:Project,options:extras::AudioAnalysisOptions)->Result<extras::AudioAnalysis,String>{tauri::async_runtime::spawn_blocking(move||{validate(&app,&project)?;extras::analyze_audio(Path::new(&project.source),options)}).await.map_err(|e|e.to_string())?}
#[tauri::command]async fn import_srt(app:AppHandle,project:Project)->Result<Option<Vec<extras::CaptionCue>>,String>{tauri::async_runtime::spawn_blocking(move||{validate(&app,&project)?;let Some(file)=app.dialog().file().add_filter("SubRip captions",&["srt"]).blocking_pick_file()else{return Ok(None)};let path=file.into_path().map_err(|e|e.to_string())?;extras::import_srt(&path).map(Some)}).await.map_err(|e|e.to_string())?}
#[tauri::command]async fn export_srt(app:AppHandle,project:Project,cues:Vec<extras::CaptionCue>)->Result<Option<String>,String>{tauri::async_runtime::spawn_blocking(move||{validate(&app,&project)?;let mut p=project;p.captions=cues;let media=engine::probe(Path::new(&p.source))?;let start=p.trim_start.clamp(0.0,(media.duration-0.08).max(0.0));let end=p.trim_end.clamp((start+0.04).min(media.duration),media.duration);let cuts=engine::captions_for_export(&p,start,end,p.speed.clamp(0.5,2.0))?;let Some(file)=app.dialog().file().set_file_name("Haze-captions.srt").add_filter("SubRip captions",&["srt"]).blocking_save_file()else{return Ok(None)};let target=file.into_path().map_err(|e|e.to_string())?;fs::write(&target,extras::format_srt(&cuts)?).map_err(|e|e.to_string())?;Ok(Some(path_text(&target)))}).await.map_err(|e|e.to_string())?}
#[tauri::command]async fn start_recording(app:AppHandle,state:State<'_,Runtime>,options:capture::Options)->Result<(),String>{
 let lock=state.session.clone();let finalizing=state.finalizing.clone();
 tauri::async_runtime::spawn_blocking(move||{
  let mut s=lock.lock().map_err(|_|"Capture state poisoned")?;
  if s.is_some()||finalizing.load(Ordering::Acquire){return Err("Another recording is already active or being saved".into())}
  *s=Some(capture::Session::create(&root(&app)?,options)?);Ok(())
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]async fn recording_status(state:State<'_,Runtime>)->Result<Option<capture::Status>,String>{
 let lock=state.session.clone();tauri::async_runtime::spawn_blocking(move||Ok(lock.lock().map_err(|_|"Capture state poisoned")?.as_mut().map(|s|s.status()))).await.map_err(|e|e.to_string())?
}
#[tauri::command]async fn pause_recording(state:State<'_,Runtime>)->Result<(),String>{
 let lock=state.session.clone();tauri::async_runtime::spawn_blocking(move||lock.lock().map_err(|_|"Capture state poisoned")?.as_mut().ok_or("No recording")?.pause()).await.map_err(|e|e.to_string())?
}
#[tauri::command]async fn resume_recording(state:State<'_,Runtime>)->Result<(),String>{
 let lock=state.session.clone();tauri::async_runtime::spawn_blocking(move||lock.lock().map_err(|_|"Capture state poisoned")?.as_mut().ok_or("No recording")?.start()).await.map_err(|e|e.to_string())?
}
#[tauri::command]async fn stop_recording(state:State<'_,Runtime>)->Result<Project,String>{
 let lock=state.session.clone();let finalizing=state.finalizing.clone();
 tauri::async_runtime::spawn_blocking(move||{
  let (s,_guard)={let mut slot=lock.lock().map_err(|_|"Capture state poisoned")?;let s=slot.take().ok_or("No recording")?;finalizing.store(true,Ordering::Release);(s,FinalizingGuard(finalizing.clone()))};
  s.finish()
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]async fn cancel_recording(state:State<'_,Runtime>)->Result<String,String>{
 let lock=state.session.clone();let finalizing=state.finalizing.clone();
 tauri::async_runtime::spawn_blocking(move||{
  let (s,_guard)={let mut slot=lock.lock().map_err(|_|"Capture state poisoned")?;let s=slot.take().ok_or("No recording")?;finalizing.store(true,Ordering::Release);(s,FinalizingGuard(finalizing.clone()))};
  s.cancel()
 }).await.map_err(|e|e.to_string())?
}
fn main(){tauri::Builder::default().manage(Runtime::default()).plugin(tauri_plugin_dialog::init()).on_window_event(|w,event|{if let tauri::WindowEvent::CloseRequested{api,..}=event{let state=w.state::<Runtime>();if state.finalizing.load(Ordering::Acquire)||state.session.try_lock().map(|s|s.is_some()).unwrap_or(true){api.prevent_close();let _=tauri::Emitter::emit(w,"capture-close-blocked",());}}}).invoke_handler(tauri::generate_handler![list_sources,tool_check,capture_capabilities,test_capture_encoder,import_video,open_project,save_project,export_project,choose_background,thumbs,analyze_audio,import_srt,export_srt,start_recording,recording_status,pause_recording,resume_recording,stop_recording,cancel_recording]).run(tauri::generate_context!()).expect("Haze Studio could not start");}
