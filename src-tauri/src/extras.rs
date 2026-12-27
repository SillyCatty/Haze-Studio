//! Local, offline media analysis and subtitle helpers.
//! No audio is retained or transmitted; FFmpeg PCM is consumed in bounded chunks.
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
};

const SAMPLE_RATE: usize = 8_000;
const WINDOW_SAMPLES: usize = SAMPLE_RATE / 50; // 20ms
const MAX_CUES: usize = 20_000;
const MAX_SRT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_SILENCES: usize = 20_000;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AudioAnalysisOptions {
    pub track_index: usize,
    pub threshold_db: f64,
    pub min_silence_seconds: f64,
    pub bins: usize,
}

impl Default for AudioAnalysisOptions {
    fn default() -> Self {
        Self {
            track_index: 0,
            threshold_db: -42.0,
            min_silence_seconds: 0.6,
            bins: 192,
        }
    }
}

impl AudioAnalysisOptions {
    fn validate(&self) -> Result<(), String> {
        if self.track_index >= 64
            || !self.threshold_db.is_finite()
            || !(-90.0..=-15.0).contains(&self.threshold_db)
            || !self.min_silence_seconds.is_finite()
            || !(0.1..=60.0).contains(&self.min_silence_seconds)
            || !(32..=1_200).contains(&self.bins)
        {
            return Err("Invalid audio analysis options".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Interval {
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioAnalysis {
    pub duration: f64,
    pub waveform: Vec<f32>,
    pub silences: Vec<Interval>,
    pub audible_intervals: Vec<Interval>,
    pub track_index: usize,
    pub threshold_db: f64,
    /// Peak and RMS are measured on decoded mono 8kHz samples, not true-peak values.
    pub peak_amplitude: f64,
    pub rms_amplitude: f64,
    pub near_full_scale_ratio: f64,
}

/// Incrementally coalesce peak blocks, keeping memory proportional to requested bins
/// even for long recordings. Peak values are linear full-scale amplitudes (0..=1).
struct Peaks {
    blocks: Vec<f32>,
    block_samples: u64,
    pending_peak: f32,
    pending_samples: u64,
    limit: usize,
}

impl Peaks {
    fn new(bins: usize) -> Self {
        Self {
            blocks: Vec::with_capacity(bins * 4),
            block_samples: WINDOW_SAMPLES as u64,
            pending_peak: 0.0,
            pending_samples: 0,
            limit: bins * 4,
        }
    }

    fn push(&mut self, peak: f32) {
        self.pending_peak = self.pending_peak.max(peak);
        self.pending_samples += 1;
        if self.pending_samples == self.block_samples {
            self.blocks.push(self.pending_peak);
            self.pending_peak = 0.0;
            self.pending_samples = 0;
            if self.blocks.len() >= self.limit {
                let half = self.blocks.len() / 2;
                for i in 0..half {
                    self.blocks[i] = self.blocks[i * 2].max(self.blocks[i * 2 + 1]);
                }
                self.blocks.truncate(half);
                self.block_samples *= 2;
            }
        }
    }

    fn finish(mut self, count: u64, bins: usize) -> Vec<f32> {
        if self.pending_samples > 0 {
            self.blocks.push(self.pending_peak);
        }
        let mut result = vec![0.0f32; bins];
        if count == 0 {
            return result;
        }
        // Cover each output bin with at least one source block. For short clips
        // the repeated values intentionally fill the complete timeline.
        for (i, out) in result.iter_mut().enumerate() {
            let from = (count as f64 * i as f64 / bins as f64 / self.block_samples as f64) as usize;
            let to = ((count as f64 * (i + 1) as f64 / bins as f64 / self.block_samples as f64)
                .ceil() as usize).max(from + 1);
            let from = from.min(self.blocks.len().saturating_sub(1));
            let to = to.min(self.blocks.len());
            for peak in &self.blocks[from..to] {
                *out = out.max(*peak);
            }
        }
        result
    }
}

struct Analyzer {
    options: AudioAnalysisOptions,
    peaks: Peaks,
    total: u64,
    square_sum: f64,
    total_square_sum: f64,
    peak_amplitude: f64,
    near_full_scale_samples: u64,
    window_count: usize,
    silence_start: Option<u64>,
    threshold_square: f64,
    silences: Vec<Interval>,
}

impl Analyzer {
    fn new(options: AudioAnalysisOptions) -> Result<Self, String> {
        options.validate()?;
        Ok(Self {
            peaks: Peaks::new(options.bins),
            threshold_square: 10f64.powf(options.threshold_db / 10.0),
            options,
            total: 0,
            square_sum: 0.0,
            total_square_sum: 0.0,
            peak_amplitude: 0.0,
            near_full_scale_samples: 0,
            window_count: 0,
            silence_start: None,
            silences: Vec::new(),
        })
    }

    fn push(&mut self, sample: i16) -> Result<(), String> {
        let amplitude = f64::from(sample) / 32768.0;
        self.peaks.push(amplitude.abs() as f32);
        self.square_sum += amplitude * amplitude;
        self.total_square_sum += amplitude * amplitude;
        self.peak_amplitude = self.peak_amplitude.max(amplitude.abs());
        if amplitude.abs() >= 0.99 { self.near_full_scale_samples += 1; }
        self.total += 1;
        self.window_count += 1;
        if self.window_count >= WINDOW_SAMPLES {
            self.finish_window()?;
        }
        Ok(())
    }

    fn finish_window(&mut self) -> Result<(), String> {
        if self.window_count == 0 {
            return Ok(());
        }
        let start = self.total - self.window_count as u64;
        let silent = self.square_sum / self.window_count as f64 <= self.threshold_square;
        if silent {
            self.silence_start.get_or_insert(start);
        } else {
            self.end_silence(start)?;
        }
        self.square_sum = 0.0;
        self.window_count = 0;
        Ok(())
    }

    fn end_silence(&mut self, end: u64) -> Result<(), String> {
        if let Some(start) = self.silence_start.take() {
            let length = (end - start) as f64 / SAMPLE_RATE as f64;
            if length >= self.options.min_silence_seconds {
                if self.silences.len() >= MAX_SILENCES {
                    return Err("Too many silence intervals; increase minimum duration".into());
                }
                self.silences.push(Interval {
                    start: start as f64 / SAMPLE_RATE as f64,
                    end: end as f64 / SAMPLE_RATE as f64,
                });
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<AudioAnalysis, String> {
        self.finish_window()?;
        self.end_silence(self.total)?;
        let duration = self.total as f64 / SAMPLE_RATE as f64;
        let mut audible_intervals = Vec::new();
        let mut cursor = 0.0;
        for interval in &self.silences {
            if interval.start > cursor {
                audible_intervals.push(Interval { start: cursor, end: interval.start });
            }
            cursor = interval.end;
        }
        if cursor < duration {
            audible_intervals.push(Interval { start: cursor, end: duration });
        }
        if self.total == 0 {
            return Err("No decodable audio samples found on the selected track".into());
        }
        Ok(AudioAnalysis {
            duration,
            waveform: self.peaks.finish(self.total, self.options.bins),
            silences: self.silences,
            audible_intervals,
            track_index: self.options.track_index,
            threshold_db: self.options.threshold_db,
            peak_amplitude: self.peak_amplitude,
            rms_amplitude: (self.total_square_sum / self.total as f64).sqrt(),
            near_full_scale_ratio: self.near_full_scale_samples as f64 / self.total as f64,
        })
    }
}

/// Analyze one explicitly selected audio track in a local media file. Silence
/// means low RMS amplitude, not absence of speech. All times are source seconds.
/// This is blocking work; call via Tauri's spawn_blocking.
pub fn analyze_audio(path: &Path, options: AudioAnalysisOptions) -> Result<AudioAnalysis, String> {
    let mut analyzer = Analyzer::new(options)?;
    if !path.is_file() {
        return Err("The selected media file does not exist".into());
    }
    let mut command = Command::new("ffmpeg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let track = format!("0:a:{}", analyzer.options.track_index);
    let mut child = command
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-protocol_whitelist", "file,pipe", "-threads", "1", "-filter_threads", "1", "-i"])
        .arg(path)
        .args(["-map", &track, "-vn", "-sn", "-dn", "-ac", "1", "-ar", "8000", "-c:a", "pcm_s16le", "-f", "s16le", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not launch FFmpeg: {e}"))?;
    let Some(mut out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("FFmpeg audio pipe unavailable".into());
    };
    let Some(mut err) = child.stderr.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("FFmpeg error pipe unavailable".into());
    };
    let errors = std::thread::spawn(move || {
        let mut head = Vec::new();
        // Drain the pipe to prevent deadlock, retaining only enough for diagnosis.
        let _ = err.by_ref().take(4096).read_to_end(&mut head);
        let _ = io::copy(&mut err, &mut io::sink());
        String::from_utf8_lossy(&head).trim().to_owned()
    });
    let decoded = (|| {
        let mut bytes = [0u8; 16_384];
        let mut remainder = None;
        loop {
            let n = match out.read(&mut bytes) {
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("Failed reading audio samples: {e}")),
            };
            if n == 0 {
                break;
            }
            let mut start = 0;
            if let Some(first) = remainder.take() {
                analyzer.push(i16::from_le_bytes([first, bytes[0]]))?;
                start = 1;
            }
            let pairs = bytes[start..n].chunks_exact(2);
            remainder = pairs.remainder().first().copied();
            for pair in pairs {
                analyzer.push(i16::from_le_bytes([pair[0], pair[1]]))?;
            }
        }
        if remainder.is_some() {
            return Err("FFmpeg returned incomplete PCM sample".into());
        }
        Ok(())
    })();
    drop(out);
    if decoded.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| format!("FFmpeg process error: {e}"));
    let errors = errors.join().unwrap_or_default();
    decoded?;
    if !status?.success() {
        return Err(if errors.is_empty() {
            "Audio track unavailable or could not be decoded".into()
        } else {
            format!("FFmpeg audio analysis failed: {errors}")
        });
    }
    analyzer.finish()
}

/// Caption text is plain text data; render using textContent rather than HTML.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CaptionCue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

fn decode_srt(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() as u64 > MAX_SRT_BYTES {
        return Err("Subtitle file is larger than 4 MiB".into());
    }
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        if (bytes.len() - 2) % 2 != 0 {
            return Err("Invalid UTF-16 subtitle file".into());
        }
        let little = bytes[0] == 0xFF;
        let words: Vec<u16> = bytes[2..].chunks_exact(2).map(|p| {
            if little { u16::from_le_bytes([p[0], p[1]]) }
            else { u16::from_be_bytes([p[0], p[1]]) }
        }).collect();
        String::from_utf16(&words).map_err(|_| "Invalid UTF-16 subtitle file".into())
    } else {
        let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        String::from_utf8(bytes.to_vec()).map_err(|_| "Subtitles must be UTF-8 or BOM-marked UTF-16".into())
    }
}

fn timestamp(value: &str) -> Option<f64> {
    let value = value.trim();
    let (main, fraction) = value.split_once([',', '.'])?;
    if fraction.len() != 3 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut chunks = main.split(':');
    let h = chunks.next()?.parse::<u64>().ok()?;
    let m = chunks.next()?.parse::<u64>().ok()?;
    let s = chunks.next()?.parse::<u64>().ok()?;
    if chunks.next().is_some() || h > 9_999 || m >= 60 || s >= 60 {
        return None;
    }
    Some((h * 3600 + m * 60 + s) as f64 + fraction.parse::<u64>().ok()? as f64 / 1000.0)
}

fn parse_block(block: &[&str], number: usize) -> Result<CaptionCue, String> {
    let invalid = || format!("Invalid timing or text in subtitle cue {number}");
    let line = if block[0].contains("-->") { 0 }
        else if block[0].trim().parse::<u64>().is_ok() { 1 }
        else { return Err(invalid()); };
    let (start, end) = block.get(line).ok_or_else(invalid)?.split_once("-->").ok_or_else(invalid)?;
    let start = timestamp(start).ok_or_else(invalid)?;
    // An SRT file can include positioning metadata after the end timestamp.
    let end = timestamp(end.split_whitespace().next().ok_or_else(invalid)?).ok_or_else(invalid)?;
    let text = block[line + 1..].join("\n");
    if end <= start || text.trim().is_empty() {
        return Err(invalid());
    }
    Ok(CaptionCue { start, end, text })
}

/// Import UTF-8/UTF-16 SubRip captions with multiline text and overlapping cues.
/// Source timings are preserved; the return order is chronological.
pub fn parse_srt(bytes: &[u8]) -> Result<Vec<CaptionCue>, String> {
    let text = decode_srt(bytes)?.replace("\r\n", "\n").replace('\r', "\n");
    if text.contains('\0') {
        return Err("Subtitle file contains invalid null characters".into());
    }
    let mut cues = Vec::new();
    let mut block = Vec::new();
    for line in text.lines().chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if !block.is_empty() {
                if cues.len() >= MAX_CUES {
                    return Err("Subtitle file contains too many cues".into());
                }
                cues.push(parse_block(&block, cues.len() + 1)?);
                block.clear();
            }
        } else {
            block.push(line);
        }
    }
    cues.sort_by(|a, b| a.start.total_cmp(&b.start).then_with(|| a.end.total_cmp(&b.end)));
    Ok(cues)
}

pub fn import_srt(path: &Path) -> Result<Vec<CaptionCue>, String> {
    let file = File::open(path).map_err(|e| format!("Could not read subtitles: {e}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_SRT_BYTES + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    parse_srt(&bytes)
}

fn format_timestamp(seconds: f64) -> String {
    let ms = (seconds * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

fn valid_cue(cue: &CaptionCue) -> bool {
    cue.start.is_finite() && cue.end.is_finite() && cue.start >= 0.0
        && cue.end > cue.start && cue.end < 36_000_000.0
        && !cue.text.trim().is_empty() && !cue.text.contains('\0')
}

/// Serialize cues to UTF-8 SubRip; malformed timing cannot reach the renderer.
pub fn format_srt(cues: &[CaptionCue]) -> Result<String, String> {
    if cues.len() > MAX_CUES {
        return Err("Too many subtitle cues".into());
    }
    let mut text = String::new();
    for (i, cue) in cues.iter().enumerate() {
        if !valid_cue(cue) {
            return Err(format!("Invalid subtitle cue {}", i + 1));
        }
        let content = cue.text.replace("\r\n", "\n").replace('\r', "\n");
        // Preserve multiline text but prevent empty structural separator lines.
        let content = content.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
        use std::fmt::Write;
        let _ = writeln!(text, "{}\n{} --> {}\n{}\n", i + 1, format_timestamp(cue.start), format_timestamp(cue.end), content);
        if text.len() as u64 > MAX_SRT_BYTES {
            return Err("Subtitle output exceeds 4 MiB".into());
        }
    }
    Ok(text)
}

/// Clip imported source-caption timings to a source trim range, offset to the
/// output start, and divide by playback speed. Useful for trimmed MP4 sidecars.
pub fn retime_cues(cues: &[CaptionCue], trim_start: f64, trim_end: f64, speed: f64) -> Result<Vec<CaptionCue>, String> {
    if !trim_start.is_finite() || !trim_end.is_finite() || trim_start < 0.0 || trim_end <= trim_start
        || !speed.is_finite() || !(0.1..=10.0).contains(&speed) || cues.len() > MAX_CUES {
        return Err("Invalid caption timeline".into());
    }
    let mut result = Vec::new();
    for cue in cues {
        if !valid_cue(cue) {
            return Err("Invalid subtitle cue".into());
        }
        let start = cue.start.max(trim_start);
        let end = cue.end.min(trim_end);
        if end > start {
            result.push(CaptionCue {
                start: (start - trim_start) / speed,
                end: (end - trim_start) / speed,
                text: cue.text.clone(),
            });
        }
    }
    result.sort_by(|a, b| a.start.total_cmp(&b.start).then_with(|| a.end.total_cmp(&b.end)));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waveform_and_exact_middle_silence() {
        let mut a = Analyzer::new(AudioAnalysisOptions::default()).unwrap();
        for n in 0..SAMPLE_RATE * 3 {
            let sample = if (SAMPLE_RATE..SAMPLE_RATE * 2).contains(&n) { 0 }
                else if n % 2 == 0 { 8192 } else { -8192 };
            a.push(sample).unwrap();
        }
        let result = a.finish().unwrap();
        assert_eq!(result.duration, 3.0);
        assert_eq!(result.silences, vec![Interval { start: 1.0, end: 2.0 }]);
        assert_eq!(result.audible_intervals.len(), 2);
        assert_eq!(result.waveform.len(), 192);
        assert_eq!(result.waveform[96], 0.0);
        assert_eq!(result.waveform[10], 0.25);
        assert_eq!(result.peak_amplitude, 0.25);
        assert!((result.rms_amplitude - (0.25 * (2f64 / 3.0).sqrt())).abs() < 1e-8);
        assert_eq!(result.near_full_scale_ratio, 0.0);
    }

    #[test]
    fn long_waveform_memory_bounded() {
        let mut a = Analyzer::new(AudioAnalysisOptions { bins: 32, ..Default::default() }).unwrap();
        for n in 0..SAMPLE_RATE * 300 {
            a.push(if n % 2 == 0 { 8192 } else { -8192 }).unwrap();
        }
        assert!(a.peaks.blocks.len() <= 128);
        let result = a.finish().unwrap();
        assert_eq!(result.waveform, vec![0.25; 32]);
        assert!(result.silences.is_empty());
    }

    #[test]
    fn cues_bom_multiline_and_clipping() {
        let captions = b"\xef\xbb\xbf2\r\n00:00:02.500 --> 00:00:04,000 X1:0\r\nBonjour\r\nworld\r\n\r\n1\r\n00:00:01,000 --> 00:00:03,000\r\nHi\r\n";
        let cues = parse_srt(captions).unwrap();
        assert_eq!(cues[0].text, "Hi");
        assert_eq!(cues[1].text, "Bonjour\nworld");
        let retimed = retime_cues(&cues, 2.0, 3.0, 2.0).unwrap();
        assert_eq!(retimed[0], CaptionCue { start: 0.0, end: 0.5, text: "Hi".into() });
        assert_eq!(retimed[1].start, 0.25);
        assert_eq!(parse_srt(format_srt(&retimed).unwrap().as_bytes()).unwrap(), retimed);
    }

    #[test]
    fn rejects_bad_timestamp_and_invalid_options() {
        assert!(parse_srt(b"1\n00:70:02,000 --> 00:00:03,000\nBad").is_err());
        assert!(parse_srt(b"0\n00:00:03,000 --> 00:00:02,000\nBad").is_err());
        assert!(Analyzer::new(AudioAnalysisOptions { bins: 0, ..Default::default() }).is_err());
        assert!(Analyzer::new(AudioAnalysisOptions { threshold_db: f64::NAN, ..Default::default() }).is_err());
    }

    #[test]
    fn accepts_utf16() {
        let mut bytes = vec![0xff, 0xfe];
        for word in "1\r\n00:00:00,000 --> 00:00:01,000\r\nЗдравей\r\n".encode_utf16() {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        assert_eq!(parse_srt(&bytes).unwrap()[0].text, "Здравей");
    }

    #[test]
    fn local_ffmpeg_synthetic_wav() {
        // Construct a synthetic 3-second PCM WAV; no external recording/input.
        let path = std::env::temp_dir().join(format!(
            "haze-synthetic-{}-{}.wav", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let len = (SAMPLE_RATE * 3 * 2) as u32;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&(SAMPLE_RATE as u32).to_le_bytes());
        wav.extend_from_slice(&(SAMPLE_RATE as u32 * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&len.to_le_bytes());
        for i in 0..SAMPLE_RATE * 3 {
            let v: i16 = if (SAMPLE_RATE..SAMPLE_RATE * 2).contains(&i) { 0 } else {
                (8192.0 * (i as f64 * std::f64::consts::TAU * 440.0 / SAMPLE_RATE as f64).sin()) as i16
            };
            wav.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(&path, wav).unwrap();
        let result = analyze_audio(&path, AudioAnalysisOptions::default());
        let _ = std::fs::remove_file(&path);
        let result = result.unwrap();
        assert_eq!(result.duration, 3.0);
        assert_eq!(result.silences, vec![Interval { start: 1.0, end: 2.0 }]);
        assert!(result.waveform[10] > 0.24);
        assert_eq!(result.waveform[96], 0.0);
    }
}



