use serde::{Deserialize, Serialize};
use std::{fs,path::{Path,PathBuf},time::{SystemTime,UNIX_EPOCH}};
#[derive(Clone,Deserialize,Serialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct Media {pub width:u32,pub height:u32,pub duration:f64,pub audio_tracks:usize}
#[derive(Clone,Deserialize,Serialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct Zoom {pub start:f64,pub end:f64,pub x:f64,pub y:f64,pub factor:f64}
#[derive(Clone,Deserialize,Serialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct Blur {pub x:f64,pub y:f64,pub width:f64,pub height:f64}
#[derive(Clone,Deserialize,Serialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct FrameRect {pub x:f64,pub y:f64,pub width:f64,pub height:f64,#[serde(default="default_fit")]pub fit:String,#[serde(default)]pub lock_aspect:bool}
fn default_fit()->String{"stretch".into()}
#[derive(Clone,Deserialize,Serialize,Debug)]
#[serde(default,rename_all="camelCase")]
pub struct Style {pub aspect:String,pub resolution:u32,pub fps:u32,pub format:String,pub background:String,pub background_image:Option<String>,pub margin:f64,pub radius:u32,pub shadow:bool,pub follow:bool,pub denoise:bool,pub mute:bool,pub frame_rect:Option<FrameRect>}
impl Default for Style{fn default()->Self{Self{aspect:"16:9".into(),resolution:1080,fps:60,format:"mp4".into(),background:"#1b2737".into(),background_image:None,margin:0.07,radius:28,shadow:true,follow:false,denoise:false,mute:false,frame_rect:None}}}
#[derive(Clone,Deserialize,Serialize,Debug)]
#[serde(rename_all="camelCase")]
pub struct Project {pub schema:u32,pub title:String,pub folder:String,pub source:String,pub proxy:String,pub segments:Vec<String>,pub media:Media,pub trim_start:f64,pub trim_end:f64,pub speed:f64,pub zooms:Vec<Zoom>,pub blurs:Vec<Blur>,#[serde(default)]pub cuts:Vec<crate::extras::Interval>,#[serde(default)]pub captions:Vec<crate::extras::CaptionCue>,pub style:Style}
pub fn id()->String{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis().to_string()}
pub fn path_text(p:&Path)->String{p.to_string_lossy().into_owned()}
impl Project{
 pub fn create(root:&Path,title:String)->Result<Self,String>{
  let path=root.join(format!("project-{}",id()));fs::create_dir_all(&path).map_err(|e|e.to_string())?;
  let p=Self{schema:1,title,folder:path_text(&path),source:String::new(),proxy:String::new(),segments:vec![],media:Media{width:0,height:0,duration:0.0,audio_tracks:0},trim_start:0.0,trim_end:0.0,speed:1.0,zooms:vec![],blurs:vec![],cuts:vec![],captions:vec![],style:Style::default()};p.save()?;Ok(p)
 }
 pub fn dir(&self)->PathBuf{PathBuf::from(&self.folder)}
 pub fn save(&self)->Result<(),String>{let dir=self.dir();fs::create_dir_all(&dir).map_err(|e|e.to_string())?;let legacy=dir.join("project.hazecapture.json");let modern=dir.join("project.hazestudio.json");let file=if legacy.exists()&&!modern.exists(){legacy}else{modern};let tmp=dir.join(format!("project-{}.tmp",id()));fs::write(&tmp,serde_json::to_string_pretty(self).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;if let Err(e)=fs::rename(&tmp,&file){return Err(format!("Project could not be saved; recovery file retained: {e}"))}Ok(())}
}
