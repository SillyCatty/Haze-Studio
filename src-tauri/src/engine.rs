use crate::model::*;
use std::{fs,path::{Path,PathBuf},process::{Command,Stdio},io::Write};
#[cfg(windows)] use std::os::windows::process::CommandExt;
use base64::{Engine as _,engine::general_purpose::STANDARD};
pub fn command(program:&str)->Command{let mut cmd=Command::new(program);#[cfg(windows)] cmd.creation_flags(0x08000000);cmd}
pub fn run(program:&str,args:&[String])->Result<Vec<u8>,String>{run_in(program,args,None)}
fn run_in(program:&str,args:&[String],dir:Option<&Path>)->Result<Vec<u8>,String>{let mut cmd=command(program);if let Some(d)=dir{cmd.current_dir(d);}let out=cmd.args(args).stdin(Stdio::null()).output().map_err(|e|format!("{program}: {e}. Install a recent FFmpeg and add it to PATH."))?;if !out.status.success(){let s=String::from_utf8_lossy(&out.stderr);return Err(format!("{program}: {}",s.chars().rev().take(3500).collect::<String>().chars().rev().collect::<String>()))}Ok(out.stdout)}
fn ss(v:f64)->String{format!("{v:.5}")}
fn num(v:f64,min:f64,max:f64,default:f64)->f64{if v.is_finite(){v.clamp(min,max.max(min))}else{default}}
fn even(x:f64)->u32{((x.max(2.0)/2.0).floor() as u32)*2}
fn even_offset(x:f64)->u32{((x.max(0.0)/2.0).floor() as u32)*2}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct FrameGeometry{room_w:u32,room_h:u32,x:u32,y:u32,manual:bool}
fn frame_geometry(style:&Style,w:u32,h:u32)->FrameGeometry{
 if let Some(r)=&style.frame_rect {
  let width=num(r.width,0.05,1.0,0.86);let height=num(r.height,0.05,1.0,0.86);
  let room_w=even(w as f64*width).min(w);let room_h=even(h as f64*height).min(h);
  let x=even_offset(w as f64*num(r.x,0.0,1.0-width,0.07)).min(w-room_w);let y=even_offset(h as f64*num(r.y,0.0,1.0-height,0.07)).min(h-room_h);
  FrameGeometry{room_w,room_h,x,y,manual:true}
 }else{let margin=num(style.margin,0.0,0.23,0.07);FrameGeometry{room_w:even(w as f64*(1.0-2.0*margin)),room_h:even(h as f64*(1.0-2.0*margin)),x:0,y:0,manual:false}}
}
fn strv(a:&[&str])->Vec<String>{a.iter().map(|s|s.to_string()).collect()}
pub fn probe(path:&Path)->Result<Media,String>{if !path.is_file(){return Err("Source not found".into())}let a=strv(&["-v","error","-show_streams","-show_format","-of","json",&path_text(path)]);let v:serde_json::Value=serde_json::from_slice(&run("ffprobe",&a)?).map_err(|e|e.to_string())?;let streams=v["streams"].as_array().ok_or("Missing streams")?;let video=streams.iter().find(|x|x["codec_type"]=="video").ok_or("No video track")?;let d=v["format"]["duration"].as_str().and_then(|x|x.parse::<f64>().ok()).or_else(||video["duration"].as_str().and_then(|x|x.parse().ok())).ok_or("No playable duration")?;let w=video["width"].as_u64().unwrap_or(0) as u32;let h=video["height"].as_u64().unwrap_or(0) as u32;if !d.is_finite()||d<=0.0||w<2||h<2{return Err("Invalid media".into())}Ok(Media{width:w,height:h,duration:d,audio_tracks:streams.iter().filter(|x|x["codec_type"]=="audio").count()})}
pub fn proxy(p:&mut Project)->Result<(),String>{
 let source=PathBuf::from(&p.source);p.media=probe(&source)?;p.trim_end=p.media.duration;
 let dest=p.dir().join("preview.webm");
 // A low-resolution WebM proxy avoids relying on Windows Media Player or proprietary codecs.
 let args=strv(&["-hide_banner","-loglevel","error","-y","-i",&p.source,"-vf","scale=960:540:force_original_aspect_ratio=decrease:force_divisible_by=2,fps=30","-c:v","libvpx","-deadline","realtime","-cpu-used","6","-b:v","1600k","-c:a","libopus","-b:a","96k",&path_text(&dest)]);
 run("ffmpeg",&args)?;p.proxy=path_text(&dest);p.save()
}
pub fn thumbnail(source:&str,at:f64)->Result<String,String>{let args=strv(&["-v","error","-ss",&ss(num(at,0.0,10000000.0,0.0)),"-i",source,"-frames:v","1","-vf","scale=180:-2","-f","image2pipe","-c:v","mjpeg","pipe:1"]);let bytes=run("ffmpeg",&args)?;Ok(format!("data:image/jpeg;base64,{}",STANDARD.encode(bytes)))}
pub fn dimensions(st:&Style)->(u32,u32){let b=if st.format=="gif"{if st.resolution>=1080{720}else{480}}else if st.resolution>=2160{2160}else{1080};let wide=even(b as f64*16.0/9.0);match st.aspect.as_str(){"9:16"=>(b,wide),"1:1"=>(b,b),_=>(wide,b)}}
fn focus(p:&Project,time:&str)->(String,String,String){let(mut z,mut x,mut y)=("1".to_string(),".5".to_string(),".5".to_string());for a in p.zooms.iter().take(100){if !a.start.is_finite()||!a.end.is_finite()||a.end<=a.start||a.start>=p.media.duration{continue}let start=num(a.start,0.0,p.media.duration,0.0);let end=num(a.end,start,p.media.duration,start);if end-start<0.03{continue}let edge=ss(0.32f64.min((end-start)/2.0));let active=format!("between({time},{},{})",ss(start),ss(end));let ease=format!("((1-cos(PI*max(0,min(1,min(({time}-{})/{edge},({}-{time})/{edge})))))/2)",ss(start),ss(end));z=format!("if({active},1+{}*{ease},{z})",ss(num(a.factor,1.0,3.0,1.4)-1.0));x=format!("if({active},.5+{}*{ease},{x})",ss(num(a.x,0.0,1.0,0.5)-0.5));y=format!("if({active},.5+{}*{ease},{y})",ss(num(a.y,0.0,1.0,0.5)-0.5));}(z,x,y)}
fn mask(path:&Path,w:u32,h:u32,r:u32)->Result<(),String>{let mut f=fs::File::create(path).map_err(|e|e.to_string())?;write!(f,"P5\n{w} {h}\n255\n").map_err(|e|e.to_string())?;let radius=r.min(w/2).min(h/2) as f64;let mut row=vec![0u8;w as usize];for y in 0..h{for x in 0..w{let dx=((x as f64-(w as f64-1.0)/2.0).abs()-(w as f64/2.0-radius)).max(0.0);let dy=((y as f64-(h as f64-1.0)/2.0).abs()-(h as f64/2.0-radius)).max(0.0);row[x as usize]=if radius==0.0{255}else{((radius+0.5-(dx*dx+dy*dy).sqrt())*255.0).round().clamp(0.0,255.0) as u8};}f.write_all(&row).map_err(|e|e.to_string())?;}Ok(())}
/// Non-destructive removed intervals use the original source clock; merge overlaps before rendering.
pub fn kept_ranges(p:&Project,start:f64,end:f64)->Result<Vec<crate::extras::Interval>,String>{
 use crate::extras::Interval;
 if p.cuts.len()>120{return Err("This alpha supports up to 120 cut ranges. Merge or remove some cuts.".into())}
 let mut cuts=p.cuts.iter().filter(|x|x.start.is_finite()&&x.end.is_finite()&&x.end>x.start).map(|x|Interval{start:x.start.max(start),end:x.end.min(end)}).filter(|x|x.end-x.start>=0.02).collect::<Vec<_>>();
 cuts.sort_by(|a,b|a.start.total_cmp(&b.start));let mut cursor=start;let mut result=Vec::new();
 for c in cuts{if c.start>cursor+0.02{result.push(Interval{start:cursor,end:c.start});}cursor=cursor.max(c.end)}
 if cursor<end-0.02{result.push(Interval{start:cursor,end})}if result.is_empty(){return Err("The trimmed selection is entirely removed. Restore at least a small part.".into())}Ok(result)
}
pub fn captions_for_export(p:&Project,start:f64,end:f64,speed:f64)->Result<Vec<crate::extras::CaptionCue>,String>{
 let mut out=vec![];let mut offset=0.0;
 for range in kept_ranges(p,start,end)?{let mut items=crate::extras::retime_cues(&p.captions,range.start,range.end,speed)?;for c in &mut items{c.start+=offset;c.end+=offset;}out.extend(items);offset+=(range.end-range.start)/speed;}
 out.sort_by(|a,b|a.start.total_cmp(&b.start));Ok(out)
}
pub fn export(p:&Project,dest:&Path)->Result<Media,String>{
 let src=PathBuf::from(&p.source);if src==dest||dest.canonicalize().ok()==src.canonicalize().ok()&&dest.exists(){return Err("Exports cannot overwrite the original video".into())}let media=probe(&src)?;
 let start=num(p.trim_start,0.0,(media.duration-0.08).max(0.0),0.0);let end=num(p.trim_end,(start+0.04).min(media.duration),media.duration,media.duration);let speed=num(p.speed,0.5,2.0,1.0);let duration=(end-start)/speed;let ranges=kept_ranges(p,start,end)?;let out_duration=ranges.iter().map(|r|(r.end-r.start)/speed).sum::<f64>();let gif=p.style.format=="gif";let fps=if gif{15}else if p.style.fps==30{30}else{60};let (w,h)=dimensions(&p.style);
 let (mut cw,mut ch)=(even(media.width as f64),even(media.height as f64));let geo=frame_geometry(&p.style,w,h);let(rw,rh)=(geo.room_w,geo.room_h);let fit_mode=p.style.frame_rect.as_ref().map(|r|r.fit.as_str()).filter(|s|["stretch","contain","cover"].contains(s)).unwrap_or(if p.style.follow{"cover"}else{"contain"});
 let mut a=strv(&["-hide_banner","-loglevel","error","-y","-ss",&ss(start),"-t",&ss(end-start),"-i",&p.source]);let mut filters=vec![format!("[0:v]setpts=(PTS-STARTPTS)/{},crop={cw}:{ch}:0:0[v0]",ss(speed))];let mut current="v0".to_string();
 for (i,b) in p.blurs.iter().take(16).enumerate(){let x=even(num(b.x,0.0,0.98,0.0)*cw as f64).saturating_sub(2).min(cw-2);let y=even(num(b.y,0.0,0.98,0.0)*ch as f64).saturating_sub(2).min(ch-2);let bw=even(num(b.width,0.01,1.0,0.2)*cw as f64).min(cw-x);let bh=even(num(b.height,0.01,1.0,0.2)*ch as f64).min(ch-y);if bw<8||bh<8{continue}let r=(bw.min(bh)/4).saturating_sub(1).clamp(1,18);filters.push(format!("[{current}]split=2[a{i}][b{i}];[b{i}]crop={bw}:{bh}:{x}:{y},boxblur={r}:2[bb{i}];[a{i}][bb{i}]overlay={x}:{y}[p{i}]"));current=format!("p{i}");}
 if fit_mode=="cover"{let ar=rw as f64/rh as f64;let cropw=even((cw as f64).min(ch as f64*ar));let croph=even((ch as f64).min(cw as f64/ar));let(_,x,y)=if p.style.follow{focus(p,&format!("(t*{}+{})",ss(speed),ss(start)))}else{("1".into(),".5".into(),".5".into())};filters.push(format!("[{current}]crop={cropw}:{croph}:x='max(0,min(iw-ow,iw*({x})-ow/2))':y='max(0,min(ih-oh,ih*({y})-oh/2))'[follow]"));current="follow".into();cw=cropw;ch=croph;}
 let fit=(rw as f64/cw as f64).min(rh as f64/ch as f64);
 let (vw,vh)=if geo.manual&&(fit_mode=="stretch"||fit_mode=="cover"){(rw,rh)}else{(even(cw as f64*fit).min(rw),even(ch as f64*fit).min(rh))};
 let(fw,fh)=if geo.manual{(rw,rh)}else{(vw,vh)};let(ox,oy)=if geo.manual{(geo.x,geo.y)}else{((w-fw)/2,(h-fh)/2)};
 let(z,x,y)=focus(p,&format!("(on/{fps}*{}+{})",ss(speed),ss(start)));let sample=(cw as f64/vw as f64).clamp(1.0,2.0);let sw=even(vw as f64*sample);let sh=even(vh as f64*sample);
 filters.push(format!("[{current}]fps={fps},scale={sw}:{sh}:flags=bilinear,zoompan=z='{z}':x='max(0,min(iw-iw/zoom,iw*({x})-iw/zoom/2))':y='max(0,min(ih-ih/zoom,ih*({y})-ih/zoom/2))':d=1:s={vw}x{vh}:fps={fps},setsar=1[focused]"));
 if fw!=vw||fh!=vh{filters.push(format!("[focused]pad={fw}:{fh}:(ow-iw)/2:(oh-ih)/2:color=0x050609[screen]"));}else{filters.push("[focused]null[screen]".into());}
 let m=p.dir().join(format!(".mask-{}.pgm",id()));mask(&m,fw,fh,p.style.radius.min(100))?;a.extend(strv(&["-loop","1","-framerate",&fps.to_string(),"-i",&path_text(&m)]));filters.push("[screen][1:v]alphamerge,format=yuva420p[rounded]".into());
 if let Some(bg)=p.style.background_image.as_ref().filter(|x|Path::new(x).is_file()){a.extend(strv(&["-loop","1","-framerate",&fps.to_string(),"-i",bg]));filters.push(format!("[2:v]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1[bg0]"));}else{let c=p.style.background.trim_start_matches('#');let safe=if c.len()==6&&c.chars().all(|v|v.is_ascii_hexdigit()){c}else{"1b2737"};filters.push(format!("color=c=0x{safe}:s={w}x{h}:r={fps}:d={}[bg0]",ss(duration)));}
 if p.style.shadow{filters.push(format!("[bg0]drawbox=x={}:y={}:w={fw}:h={fh}:color=black@0.25:t=fill[bg]",ox+7,oy+12))}else{filters.push("[bg0]null[bg]".into());}filters.push(format!("[bg][rounded]overlay={ox}:{oy}:shortest=1[composite]"));
 let audio=!gif&&!p.style.mute&&media.audio_tracks>0;
 if audio{let af=format!("atempo={}{}",ss(speed),if p.style.denoise{",afftdn=nf=-28"}else{""});let n=media.audio_tracks.min(8);if n>1{let inputs=(0..n).map(|i|format!("[0:a:{i}]")).collect::<String>();filters.push(format!("{inputs}amix=inputs={n}:normalize=1,{af}[audio0]"));}else{filters.push(format!("[0:a:0]{af}[audio0]"));}}
 let n=ranges.len();
 let changed=n>1||(ranges[0].start-start).abs()>0.01||(ranges[0].end-end).abs()>0.01;
 let mut final_video="composite".to_string();let mut final_audio="audio0".to_string();
 if changed{
  if n>1{filters.push(format!("[composite]split={n}{}",(0..n).map(|i|format!("[cutvin{i}]")).collect::<String>()));if audio{filters.push(format!("[audio0]asplit={n}{}",(0..n).map(|i|format!("[cutain{i}]")).collect::<String>()));}}
  for (i,r) in ranges.iter().enumerate(){let from=ss((r.start-start)/speed);let to=ss((r.end-start)/speed);let vi=if n>1{format!("cutvin{i}")}else{"composite".into()};filters.push(format!("[{vi}]trim=start={from}:end={to},setpts=PTS-STARTPTS[cutv{i}]"));if audio{let ai=if n>1{format!("cutain{i}")}else{"audio0".into()};filters.push(format!("[{ai}]atrim=start={from}:end={to},asetpts=PTS-STARTPTS[cuta{i}]"));}}
  if n==1{final_video="cutv0".into();if audio{final_audio="cuta0".into();}}else{
   let inputs=(0..n).map(|i|if audio{format!("[cutv{i}][cuta{i}]")}else{format!("[cutv{i}]")}).collect::<String>();
   if audio{filters.push(format!("{inputs}concat=n={n}:v=1:a=1[cutvideo][cutaudio]"));final_audio="cutaudio".into()}else{filters.push(format!("{inputs}concat=n={n}:v=1:a=0[cutvideo]"));}final_video="cutvideo".into();
  }
 }
 let mut subfile=None;
 if !p.captions.is_empty(){let cues=captions_for_export(p,start,end,speed)?;if !cues.is_empty(){let name=format!(".captions-{}.srt",id());let sub=p.dir().join(&name);fs::write(&sub,crate::extras::format_srt(&cues)?).map_err(|e|e.to_string())?;
  filters.push(format!("[{final_video}]subtitles=filename='{name}':force_style='FontName=Segoe UI,FontSize=20,Outline=2,Alignment=2,MarginV=24'[captioned]"));final_video="captioned".into();subfile=Some(sub);
 }}
 if gif{filters.push(format!("[{final_video}]split=2[x1][x2];[x1]palettegen=stats_mode=diff[pal];[x2][pal]paletteuse[outv]"))}else{filters.push(format!("[{final_video}]format=yuv420p[outv]"))}
 a.extend(strv(&["-filter_complex",&filters.join(";"),"-map","[outv]"]));if audio{a.extend(strv(&["-map",&format!("[{final_audio}]"),"-c:a","aac","-b:a","192k"]));}else{a.push("-an".into());}if !gif{a.extend(strv(&["-c:v","libx264","-preset","fast","-crf","20","-movflags","+faststart"]));}a.extend(strv(&["-t",&ss(out_duration),&path_text(dest)]));let result=run_in("ffmpeg",&a,Some(&p.dir()));let _=fs::remove_file(m);if let Some(s)=subfile{let _=fs::remove_file(s);}result?;probe(dest)
}
#[cfg(test)] mod tests{
 use super::*;
 #[test]fn manual_frame_geometry(){let mut st=Style::default();st.frame_rect=Some(FrameRect{x:0.1,y:0.2,width:0.4,height:0.5,fit:"stretch".into(),lock_aspect:false});let g=frame_geometry(&st,1920,1080);assert_eq!((g.x,g.y,g.room_w,g.room_h),(192,216,768,540));st.frame_rect.as_mut().unwrap().x=9.0;let g=frame_geometry(&st,1920,1080);assert_eq!(g.x,1152);}
 #[test]fn size(){let mut st=Style::default();assert_eq!(dimensions(&st),(1920,1080));st.aspect="9:16".into();assert_eq!(dimensions(&st),(1080,1920));}
 #[test]fn synthetic_export(){let root=std::env::temp_dir().join(format!("hazecap-test-{}",id()));fs::create_dir_all(&root).unwrap();let mut p=Project::create(&root,"fixture".into()).unwrap();let source=p.dir().join("fixture.mp4");run("ffmpeg",&strv(&["-v","error","-y","-f","lavfi","-i","testsrc2=s=640x360:r=30:d=2","-f","lavfi","-i","sine=frequency=440:duration=2","-c:v","libx264","-c:a","aac","-shortest",&path_text(&source)])).unwrap();p.source=path_text(&source);proxy(&mut p).unwrap();p.zooms.push(Zoom{start:0.25,end:1.7,x:0.7,y:0.4,factor:1.5});p.blurs.push(Blur{x:0.05,y:0.05,width:0.2,height:0.2});p.style.aspect="9:16".into();p.style.follow=true;p.style.fps=30;let m=export(&p,&p.dir().join("output.mp4")).unwrap();assert_eq!((m.width,m.height),(1080,1920));assert_eq!(m.audio_tracks,1);p.style.frame_rect=Some(FrameRect{x:0.1,y:0.15,width:0.45,height:0.60,fit:"stretch".into(),lock_aspect:false});p.style.follow=false;let transformed=export(&p,&p.dir().join("transformed.mp4")).unwrap();assert_eq!((transformed.width,transformed.height),(1080,1920));p.style.frame_rect.as_mut().unwrap().fit="contain".into();let contained=export(&p,&p.dir().join("contained.mp4")).unwrap();assert_eq!((contained.width,contained.height),(1080,1920));p.style.frame_rect=None;p.cuts.push(crate::extras::Interval{start:0.4,end:0.75});p.cuts.push(crate::extras::Interval{start:1.0,end:1.2});p.captions.push(crate::extras::CaptionCue{start:0.1,end:1.7,text:"Haze synthetic caption".into()});let edited=export(&p,&p.dir().join("cut-caption.mp4")).unwrap();assert_eq!(edited.audio_tracks,1);assert!(edited.duration>1.3&&edited.duration<1.6,"duration {}",edited.duration);let retimed=captions_for_export(&p,0.0,p.media.duration,1.0).unwrap();assert_eq!(retimed.len(),3);p.cuts.clear();p.captions.clear();p.style.format="gif".into();p.style.resolution=480;p.style.aspect="1:1".into();p.style.follow=false;let m=export(&p,&p.dir().join("output.gif")).unwrap();assert_eq!((m.width,m.height),(480,480));assert!(thumbnail(&p.source,0.5).unwrap().starts_with("data:image/jpeg;base64,"));}
}
