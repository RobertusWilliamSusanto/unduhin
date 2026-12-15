use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Mutex;

use crate::downloader::{
    attach_child_to_job, cleanup_staging_with_retry, configure_command, move_to_downloads,
    JobObject,
};
use crate::engine::{get_engine_status, resolve_engine_paths};
use crate::validator::resolve_unique_destination_with_allowed;

const ALLOWED_MEDIA_INPUT_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "mp3", "m4a", "wav", "flac", "ogg",
];

const BLOCKED_PLAYLIST_EXTS: &[&str] = &[
    "m3u8", "m3u", "pls", "txt", "concat", "ffconcat", "sdp", "asx",
];

const ALLOWED_MEDIA_OUTPUT_EXTS: &[&str] = &[
    "mp4", "mkv", "mov", "webm", "mp3", "m4a", "wav", "flac", "ogg",
];
const MKV_COPY_AUDIO: &[&str] = &[
    "aac",
    "opus",
    "vorbis",
    "mp3",
    "flac",
    "ac3",
    "eac3",
    "pcm_s16le",
];

#[derive(Clone, Debug, Serialize)]
pub struct LocalFileInfo {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct MediaFileInfo {
    pub path: String,
    pub name: String,
    pub file_size_bytes: u64,
    pub source_ext: String,
    pub duration_secs: Option<f64>,
    pub has_video: bool,
    pub has_audio: bool,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MediaOutputFormat {
    Mp4,
    Mkv,
    Mov,
    Webm,
    Mp3,
    M4a,
    Wav,
    Flac,
    Ogg,
}

impl MediaOutputFormat {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Mov => "mov",
            Self::Webm => "webm",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
        }
    }

    pub fn is_video(self) -> bool {
        matches!(self, Self::Mp4 | Self::Mkv | Self::Mov | Self::Webm)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct MediaConvertProgress {
    pub stage: String,
    pub percent: Option<f32>,
    pub message: String,
    pub output_path: Option<String>,
}

struct ActiveConvert {
    cancelled: Arc<AtomicBool>,
    job: Arc<JobObject>,
}

#[derive(Default)]
pub struct MediaConvertState {
    active: Mutex<Option<ActiveConvert>>,
}

#[derive(Deserialize)]
struct FfprobeDisposition {
    attached_pic: Option<i32>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    disposition: Option<FfprobeDisposition>,
}

#[derive(Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct FfprobeOutput {
    streams: Option<Vec<FfprobeStream>>,
    format: Option<FfprobeFormat>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbeInfo {
    pub duration_secs: Option<f64>,
    pub has_video: bool,
    pub has_audio: bool,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct AvailableEncoders {
    pub h264: Option<&'static str>,
    pub webm_video: Option<&'static str>,
    pub ogg_audio: Option<&'static str>,
}

struct ConvertContext<'a> {
    app: &'a AppHandle,
    ffmpeg_exe: &'a Path,
    ffprobe_exe: &'a Path,
    source: &'a Path,
    source_ext: &'a str,
    format: MediaOutputFormat,
    staging_dir: &'a Path,
    job: &'a Arc<JobObject>,
    cancelled: &'a Arc<AtomicBool>,
}

pub fn inspect_local_files_info(paths: Vec<String>) -> Result<Vec<LocalFileInfo>, String> {
    let mut items = Vec::with_capacity(paths.len());
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = PathBuf::from(trimmed);
        let meta = std::fs::metadata(&path)
            .map_err(|e| format!("Gagal membaca info file '{}': {e}", path.display()))?;
        if !meta.is_file() {
            return Err(format!("Path bukan file reguler: {}", path.display()));
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();
        items.push(LocalFileInfo {
            path: path.to_string_lossy().into_owned(),
            name,
            size_bytes: meta.len(),
        });
    }
    Ok(items)
}

pub fn validate_media_input(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Pilih file media lokal terlebih dahulu.".to_string());
    }

    let path = PathBuf::from(trimmed);
    let meta = std::fs::metadata(&path)
        .map_err(|_| "File media tidak ditemukan atau tidak dapat diakses.".to_string())?;
    if !meta.is_file() {
        return Err("Path yang dipilih bukan file media yang valid.".to_string());
    }

    let ext = extract_lower_ext(&path);
    if BLOCKED_PLAYLIST_EXTS.contains(&ext.as_str()) {
        return Err("Format playlist atau skrip tidak diizinkan demi keamanan.".to_string());
    }
    if !ALLOWED_MEDIA_INPUT_EXTS.contains(&ext.as_str()) {
        return Err(format!(
            "Ekstensi '.{ext}' tidak didukung. Gunakan mp4, mkv, webm, mov, avi, mp3, m4a, wav, flac, atau ogg."
        ));
    }

    Ok(path)
}

fn extract_lower_ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

pub fn validate_conversion_target(
    source_ext: &str,
    has_video: bool,
    has_audio: bool,
    target: MediaOutputFormat,
) -> Result<(), String> {
    if source_ext.eq_ignore_ascii_case(target.ext()) {
        return Err("Format tujuan sama dengan format file asal.".to_string());
    }
    if target.is_video() && !has_video {
        return Err(
            "File sumber tidak memiliki stream video sehingga tidak dapat dikonversi ke format video."
                .to_string(),
        );
    }
    if !target.is_video() && !has_audio {
        return Err("File sumber tidak memiliki stream audio untuk dikonversi.".to_string());
    }
    Ok(())
}

pub fn parse_ffprobe_json(stdout: &[u8]) -> Result<ProbeInfo, String> {
    let parsed: FfprobeOutput =
        serde_json::from_slice(stdout).map_err(|e| format!("Output ffprobe tidak valid: {e}"))?;

    let duration_secs = parsed
        .format
        .and_then(|f| f.duration)
        .and_then(|d| d.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0);

    let mut video_codec = None;
    let mut audio_codec = None;

    if let Some(streams) = parsed.streams {
        for stream in streams {
            let is_attached_pic = stream
                .disposition
                .as_ref()
                .and_then(|d| d.attached_pic)
                .is_some_and(|v| v != 0);
            match stream.codec_type.as_deref() {
                Some("video") if !is_attached_pic && video_codec.is_none() => {
                    video_codec = stream.codec_name.or_else(|| Some("unknown".to_string()));
                }
                Some("audio") if audio_codec.is_none() => {
                    audio_codec = stream.codec_name.or_else(|| Some("unknown".to_string()));
                }
                _ => {}
            }
        }
    }

    Ok(ProbeInfo {
        duration_secs,
        has_video: video_codec.is_some(),
        has_audio: audio_codec.is_some(),
        video_codec,
        audio_codec,
    })
}

pub fn parse_ffmpeg_progress_us(line: &str) -> Option<u64> {
    let trimmed = line.trim();
    if let Some(val) = trimmed.strip_prefix("out_time_us=") {
        return val.trim().parse::<u64>().ok();
    }
    if let Some(val) = trimmed.strip_prefix("out_time_ms=") {
        return val.trim().parse::<u64>().ok();
    }
    None
}

pub fn compute_progress_percent(out_us: u64, duration_secs: Option<f64>) -> Option<f32> {
    let dur = duration_secs?;
    if !dur.is_finite() || dur <= 0.0 {
        return None;
    }
    let ratio = (out_us as f64 / (dur * 1_000_000.0)) * 100.0;
    Some(ratio.clamp(0.0, 99.9) as f32)
}

pub fn pick_encoder(
    encoders_stdout: &str,
    stream_kind: char,
    candidates: &[&'static str],
) -> Option<&'static str> {
    for candidate in candidates {
        for line in encoders_stdout.lines() {
            let trimmed = line.trim_start();
            if !trimmed.starts_with(stream_kind) {
                continue;
            }
            if line.split_whitespace().nth(1) == Some(*candidate) {
                return Some(*candidate);
            }
        }
    }
    None
}

pub fn pick_h264_encoder(encoders_stdout: &str) -> Option<&'static str> {
    pick_encoder(encoders_stdout, 'V', &["libx264", "libopenh264", "h264_mf"])
}

pub fn pick_webm_video_encoder(encoders_stdout: &str) -> Option<&'static str> {
    pick_encoder(encoders_stdout, 'V', &["libvpx-vp9", "libvpx"])
}

pub fn pick_ogg_audio_encoder(encoders_stdout: &str) -> Option<&'static str> {
    pick_encoder(encoders_stdout, 'A', &["libopus", "libvorbis"])
}

fn codec_in(codec: Option<&str>, allowed: &[&str]) -> bool {
    codec.is_some_and(|c| allowed.iter().any(|a| c.eq_ignore_ascii_case(a)))
}

fn push_webm_audio_args(
    args: &mut Vec<String>,
    audio_codec: Option<&str>,
    encoders: &AvailableEncoders,
) -> Result<(), String> {
    if codec_in(audio_codec, &["opus", "vorbis"]) {
        args.extend(["-c:a".to_string(), "copy".to_string()]);
        return Ok(());
    }
    match encoders.ogg_audio {
        Some("libopus") => {
            args.extend([
                "-c:a".to_string(),
                "libopus".to_string(),
                "-b:a".to_string(),
                "128k".to_string(),
            ]);
            Ok(())
        }
        Some("libvorbis") => {
            args.extend([
                "-c:a".to_string(),
                "libvorbis".to_string(),
                "-q:a".to_string(),
                "4".to_string(),
            ]);
            Ok(())
        }
        _ => {
            Err("Encoder Opus/Vorbis (libopus/libvorbis) tidak tersedia di FFmpeg ini.".to_string())
        }
    }
}

fn push_h264_or_copy(
    args: &mut Vec<String>,
    video_codec: Option<&str>,
    copy_codecs: &[&str],
    encoders: &AvailableEncoders,
) -> Result<(), String> {
    if codec_in(video_codec, copy_codecs) {
        args.extend(["-c:v".to_string(), "copy".to_string()]);
        return Ok(());
    }
    let enc = encoders.h264.ok_or_else(|| {
        "Encoder video H.264 (libx264/libopenh264/h264_mf) tidak tersedia di FFmpeg ini."
            .to_string()
    })?;
    args.extend([
        "-c:v".to_string(),
        enc.to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
    ]);
    Ok(())
}

fn push_aac_or_copy(args: &mut Vec<String>, audio_codec: Option<&str>, copy_codecs: &[&str]) {
    if codec_in(audio_codec, copy_codecs) {
        args.extend(["-c:a".to_string(), "copy".to_string()]);
    } else {
        args.extend([
            "-c:a".to_string(),
            "aac".to_string(),
            "-b:a".to_string(),
            "192k".to_string(),
        ]);
    }
}

pub fn build_codec_args(
    probe: &ProbeInfo,
    target: MediaOutputFormat,
    encoders: &AvailableEncoders,
) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let vcodec = probe.video_codec.as_deref();
    let acodec = probe.audio_codec.as_deref();

    if target.is_video() {
        if !probe.has_video {
            return Err(
                "File sumber tidak memiliki stream video untuk dikonversi ke format video."
                    .to_string(),
            );
        }
        args.extend(["-map".to_string(), "0:v:0".to_string()]);
        if probe.has_audio {
            args.extend(["-map".to_string(), "0:a:0?".to_string()]);
        } else {
            args.push("-an".to_string());
        }
    }

    match target {
        MediaOutputFormat::Mp4 => {
            push_h264_or_copy(&mut args, vcodec, &["h264", "hevc", "mpeg4"], encoders)?;
            if probe.has_audio {
                push_aac_or_copy(&mut args, acodec, &["aac", "mp3"]);
            }
            args.extend(["-movflags".to_string(), "+faststart".to_string()]);
        }
        MediaOutputFormat::Mov => {
            push_h264_or_copy(&mut args, vcodec, &["h264", "hevc", "prores"], encoders)?;
            if probe.has_audio {
                push_aac_or_copy(&mut args, acodec, &["aac", "mp3", "alac", "pcm_s16le"]);
            }
            args.extend(["-movflags".to_string(), "+faststart".to_string()]);
        }
        MediaOutputFormat::Mkv => {
            let mkv_v = &["h264", "hevc", "vp8", "vp9", "av1", "mpeg4"];
            push_h264_or_copy(&mut args, vcodec, mkv_v, encoders)?;
            if probe.has_audio {
                push_aac_or_copy(&mut args, acodec, MKV_COPY_AUDIO);
            }
        }
        MediaOutputFormat::Webm => {
            if codec_in(vcodec, &["vp9", "vp8", "av1"]) {
                args.extend(["-c:v".to_string(), "copy".to_string()]);
            } else {
                match encoders.webm_video {
                    Some("libvpx-vp9") => args.extend([
                        "-c:v".to_string(),
                        "libvpx-vp9".to_string(),
                        "-deadline".to_string(),
                        "good".to_string(),
                        "-cpu-used".to_string(),
                        "4".to_string(),
                        "-b:v".to_string(),
                        "0".to_string(),
                        "-crf".to_string(),
                        "32".to_string(),
                    ]),
                    Some("libvpx") => args.extend([
                        "-c:v".to_string(),
                        "libvpx".to_string(),
                        "-deadline".to_string(),
                        "good".to_string(),
                        "-cpu-used".to_string(),
                        "4".to_string(),
                        "-b:v".to_string(),
                        "2M".to_string(),
                    ]),
                    _ => {
                        return Err(
                            "Encoder WEBM (libvpx-vp9/libvpx) tidak tersedia di FFmpeg ini."
                                .to_string(),
                        );
                    }
                }
            }
            if probe.has_audio {
                push_webm_audio_args(&mut args, acodec, encoders)?;
            }
        }
        MediaOutputFormat::Mp3 => {
            args.extend([
                "-vn".to_string(),
                "-c:a".to_string(),
                "libmp3lame".to_string(),
                "-q:a".to_string(),
                "2".to_string(),
            ]);
        }
        MediaOutputFormat::M4a => {
            args.push("-vn".to_string());
            if codec_in(acodec, &["aac"]) {
                args.extend(["-c:a".to_string(), "copy".to_string()]);
            } else {
                args.extend([
                    "-c:a".to_string(),
                    "aac".to_string(),
                    "-b:a".to_string(),
                    "192k".to_string(),
                ]);
            }
        }
        MediaOutputFormat::Wav => {
            args.extend([
                "-vn".to_string(),
                "-c:a".to_string(),
                "pcm_s16le".to_string(),
            ]);
        }
        MediaOutputFormat::Flac => {
            args.extend(["-vn".to_string(), "-c:a".to_string(), "flac".to_string()]);
        }
        MediaOutputFormat::Ogg => {
            args.push("-vn".to_string());
            push_webm_audio_args(&mut args, acodec, encoders)?;
        }
    }

    Ok(args)
}

fn emit_convert_progress(
    app: &AppHandle,
    stage: &str,
    percent: Option<f32>,
    message: &str,
    output_path: Option<String>,
) {
    let _ = app.emit(
        "media-convert-progress",
        MediaConvertProgress {
            stage: stage.to_string(),
            percent,
            message: message.to_string(),
            output_path,
        },
    );
}

async fn probe_media(
    ffprobe_exe: &Path,
    input_path: &Path,
    job: Option<&Arc<JobObject>>,
    cancelled: Option<&Arc<AtomicBool>>,
) -> Result<ProbeInfo, String> {
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-show_entries".to_string(),
        "format=duration:stream=codec_type,codec_name:stream_disposition=attached_pic".to_string(),
        "-of".to_string(),
        "json".to_string(),
        "--".to_string(),
        input_path.to_string_lossy().into_owned(),
    ];

    let mut cmd = configure_command(ffprobe_exe, &args);
    let child = cmd
        .spawn()
        .map_err(|e| format!("Gagal menjalankan ffprobe: {e}"))?;
    if let Some(j) = job {
        attach_child_to_job(&child, j)?;
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Gagal membaca hasil ffprobe: {e}"))?;

    if cancelled.is_some_and(|c| c.load(Ordering::SeqCst)) {
        return Err("Konversi dibatalkan oleh pengguna.".to_string());
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.lines().next().unwrap_or("File media tidak valid.");
        return Err(format!("Gagal memeriksa file media: {detail}"));
    }

    parse_ffprobe_json(&output.stdout)
}

async fn detect_available_encoders(
    ffmpeg_exe: &Path,
    job: &Arc<JobObject>,
) -> Result<AvailableEncoders, String> {
    let args = vec!["-hide_banner".to_string(), "-encoders".to_string()];
    let mut cmd = configure_command(ffmpeg_exe, &args);
    let child = cmd
        .spawn()
        .map_err(|e| format!("Gagal memeriksa daftar encoder FFmpeg: {e}"))?;
    attach_child_to_job(&child, job)?;
    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Gagal membaca encoder FFmpeg: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(AvailableEncoders {
        h264: pick_h264_encoder(&stdout),
        webm_video: pick_webm_video_encoder(&stdout),
        ogg_audio: pick_ogg_audio_encoder(&stdout),
    })
}

pub async fn inspect_media_file_info(
    app: &AppHandle,
    raw_path: String,
) -> Result<MediaFileInfo, String> {
    let source = validate_media_input(&raw_path)?;
    let engine_status = get_engine_status(app)?;
    if !engine_status.media_ready {
        return Err(
            "FFmpeg dan pustaka DLL belum tersedia. Pasang FFmpeg di tab Konversi Media dahulu."
                .to_string(),
        );
    }
    let paths = resolve_engine_paths(app)?;
    let meta = std::fs::metadata(&source)
        .map_err(|e| format!("Gagal membaca ukuran file '{}': {e}", source.display()))?;
    let probe = probe_media(&paths.ffprobe, &source, None, None).await?;
    if !probe.has_video && !probe.has_audio {
        return Err("File tidak mengandung stream video maupun audio yang valid.".to_string());
    }

    let name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("media")
        .to_string();

    Ok(MediaFileInfo {
        path: source.to_string_lossy().into_owned(),
        name,
        file_size_bytes: meta.len(),
        source_ext: extract_lower_ext(&source),
        duration_secs: probe.duration_secs,
        has_video: probe.has_video,
        has_audio: probe.has_audio,
        video_codec: probe.video_codec,
        audio_codec: probe.audio_codec,
    })
}

pub async fn run_media_convert(
    app: &AppHandle,
    state: &MediaConvertState,
    input_path: String,
    format: MediaOutputFormat,
) -> Result<String, String> {
    let source = validate_media_input(&input_path)?;
    let source_ext = extract_lower_ext(&source);
    if source_ext.eq_ignore_ascii_case(format.ext()) {
        return Err("Format tujuan sama dengan format file asal.".to_string());
    }

    let engine_status = get_engine_status(app)?;
    if !engine_status.media_ready {
        return Err(
            "FFmpeg dan pustaka DLL belum tersedia. Pasang FFmpeg di tab Konversi Media dahulu."
                .to_string(),
        );
    }
    let paths = resolve_engine_paths(app)?;

    let cancelled = Arc::new(AtomicBool::new(false));
    let job = Arc::new(JobObject::new()?);

    {
        let mut guard = state.active.lock().await;
        if guard.is_some() {
            return Err("Masih ada proses konversi media yang sedang berjalan.".to_string());
        }
        *guard = Some(ActiveConvert {
            cancelled: Arc::clone(&cancelled),
            job: Arc::clone(&job),
        });
    }

    let base_data = app
        .path()
        .app_local_data_dir()
        .map_err(|e| format!("Gagal mengakses folder data lokal: {e}"))?;
    let staging_dir = base_data
        .join("staging")
        .join(uuid::Uuid::new_v4().to_string());

    let ctx = ConvertContext {
        app,
        ffmpeg_exe: &paths.ffmpeg,
        ffprobe_exe: &paths.ffprobe,
        source: &source,
        source_ext: &source_ext,
        format,
        staging_dir: &staging_dir,
        job: &job,
        cancelled: &cancelled,
    };

    let result = execute_media_convert(&ctx).await;

    job.terminate();
    {
        let mut guard = state.active.lock().await;
        *guard = None;
    }
    cleanup_staging_with_retry(&staging_dir).await;

    if let Err(ref err_msg) = result {
        let stage = if cancelled.load(Ordering::SeqCst) {
            "cancelled"
        } else {
            "error"
        };
        emit_convert_progress(app, stage, None, err_msg, None);
    }

    result
}

async fn execute_media_convert(ctx: &ConvertContext<'_>) -> Result<String, String> {
    tokio::fs::create_dir_all(ctx.staging_dir)
        .await
        .map_err(|e| format!("Gagal membuat folder staging: {e}"))?;

    emit_convert_progress(
        ctx.app,
        "probing",
        None,
        "Memeriksa stream dan codec file...",
        None,
    );
    let probe = probe_media(
        ctx.ffprobe_exe,
        ctx.source,
        Some(ctx.job),
        Some(ctx.cancelled),
    )
    .await?;

    validate_conversion_target(ctx.source_ext, probe.has_video, probe.has_audio, ctx.format)?;

    let encoders = detect_available_encoders(ctx.ffmpeg_exe, ctx.job).await?;
    let codec_args = build_codec_args(&probe, ctx.format, &encoders)?;

    let mut args = vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-y".to_string(),
        "-protocol_whitelist".to_string(),
        "file,pipe".to_string(),
        "-i".to_string(),
        ctx.source.to_string_lossy().into_owned(),
    ];
    args.extend(codec_args);

    let staged_out = ctx.staging_dir.join(format!("output.{}", ctx.format.ext()));
    args.extend([
        "-progress".to_string(),
        "pipe:1".to_string(),
        "-nostats".to_string(),
        staged_out.to_string_lossy().into_owned(),
    ]);

    emit_convert_progress(
        ctx.app,
        "converting",
        Some(0.0),
        "Mengonversi media dengan FFmpeg...",
        None,
    );

    let mut cmd = configure_command(ctx.ffmpeg_exe, &args);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Gagal memulai FFmpeg: {e}"))?;
    attach_child_to_job(&child, ctx.job)?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Gagal membaca stdout FFmpeg.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Gagal membaca stderr FFmpeg.".to_string())?;

    let stderr_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        let mut collected = Vec::new();
        while let Ok(Some(line)) = lines.next_line().await {
            if collected.len() >= 40 {
                collected.remove(0);
            }
            collected.push(line);
        }
        collected.join("\n")
    });

    let mut stdout_lines = BufReader::new(stdout).lines();
    let mut last_emit = Instant::now();

    while let Ok(Some(line)) = stdout_lines.next_line().await {
        if ctx.cancelled.load(Ordering::SeqCst) {
            break;
        }
        if let Some(us) = parse_ffmpeg_progress_us(&line) {
            let pct = compute_progress_percent(us, probe.duration_secs);
            if last_emit.elapsed() >= Duration::from_millis(120) {
                emit_convert_progress(
                    ctx.app,
                    "converting",
                    pct,
                    "Mengonversi media dengan FFmpeg...",
                    None,
                );
                last_emit = Instant::now();
            }
        } else if line.trim() == "progress=end" {
            emit_convert_progress(
                ctx.app,
                "converting",
                Some(100.0),
                "Menyelesaikan penulisan file...",
                None,
            );
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Gagal menunggu proses FFmpeg: {e}"))?;
    let stderr_text = stderr_task.await.unwrap_or_default();

    if ctx.cancelled.load(Ordering::SeqCst) {
        return Err("Konversi dibatalkan oleh pengguna.".to_string());
    }
    if !status.success() {
        let detail = stderr_text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("FFmpeg berhenti dengan error.");
        return Err(format!("Konversi gagal: {detail}"));
    }
    if !staged_out.is_file() {
        return Err("File hasil konversi tidak ditemukan di folder staging.".to_string());
    }

    let downloads_dir = ctx
        .app
        .path()
        .download_dir()
        .map_err(|e| format!("Gagal mengakses folder Downloads: {e}"))?;
    tokio::fs::create_dir_all(&downloads_dir)
        .await
        .map_err(|e| format!("Gagal menyiapkan folder Downloads: {e}"))?;

    let stem = ctx
        .source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unduhin_media");
    let dest = resolve_unique_destination_with_allowed(
        &downloads_dir,
        stem,
        ctx.format.ext(),
        ALLOWED_MEDIA_OUTPUT_EXTS,
    )?;
    move_to_downloads(&staged_out, &dest).await?;

    let dest_str = dest.to_string_lossy().into_owned();
    emit_convert_progress(
        ctx.app,
        "done",
        Some(100.0),
        "Konversi selesai.",
        Some(dest_str.clone()),
    );
    Ok(dest_str)
}

pub async fn cancel_active_media_convert(state: &MediaConvertState) -> Result<bool, String> {
    let guard = state.active.lock().await;
    if let Some(active) = guard.as_ref() {
        active.cancelled.store(true, Ordering::SeqCst);
        active.job.terminate();
        Ok(true)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn validates_media_extensions_and_blocks_playlists() {
        let dir = std::env::temp_dir().join(format!("unduhin_media_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let valid_mp4 = dir.join("sample.mp4");
        fs::write(&valid_mp4, b"dummy").unwrap();
        assert!(validate_media_input(valid_mp4.to_str().unwrap()).is_ok());

        for ext in ["m3u8", "pls", "txt", "concat"] {
            let blocked = dir.join(format!("playlist.{ext}"));
            fs::write(&blocked, b"http://evil").unwrap();
            let err = validate_media_input(blocked.to_str().unwrap()).unwrap_err();
            assert!(err.contains("playlist") || err.contains("skrip"));
        }

        let unknown = dir.join("script.exe");
        fs::write(&unknown, b"mz").unwrap();
        assert!(validate_media_input(unknown.to_str().unwrap()).is_err());
        assert!(validate_media_input(dir.join("missing.mp4").to_str().unwrap()).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_ffprobe_ignoring_attached_pic_cover_art() {
        let json = br#"{
            "streams": [
                {"codec_type": "audio", "codec_name": "mp3", "disposition": {"attached_pic": 0}},
                {"codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}}
            ],
            "format": {"duration": "123.45"}
        }"#;
        let probe = parse_ffprobe_json(json).unwrap();
        assert!(!probe.has_video);
        assert!(probe.has_audio);
        assert_eq!(probe.video_codec, None);
        assert_eq!(probe.audio_codec.as_deref(), Some("mp3"));
        assert_eq!(probe.duration_secs, Some(123.45));
    }

    #[test]
    fn rejects_audio_only_to_video_and_same_format() {
        assert!(validate_conversion_target("mp3", false, true, MediaOutputFormat::Mp4).is_err());
        assert!(validate_conversion_target("wav", false, true, MediaOutputFormat::Webm).is_err());
        assert!(validate_conversion_target("mp4", true, true, MediaOutputFormat::Mp4).is_err());
        assert!(validate_conversion_target("mp4", true, false, MediaOutputFormat::Mp3).is_err());
        assert!(validate_conversion_target("mp4", true, true, MediaOutputFormat::Mkv).is_ok());
        assert!(validate_conversion_target("mp3", false, true, MediaOutputFormat::Ogg).is_ok());
    }

    #[test]
    fn builds_stream_copy_and_reencode_args_across_formats() {
        let encoders = AvailableEncoders {
            h264: Some("h264_mf"),
            webm_video: Some("libvpx-vp9"),
            ogg_audio: Some("libopus"),
        };

        let h264_probe = ProbeInfo {
            duration_secs: Some(60.0),
            has_video: true,
            has_audio: true,
            video_codec: Some("h264".to_string()),
            audio_codec: Some("aac".to_string()),
        };

        let mkv_args = build_codec_args(&h264_probe, MediaOutputFormat::Mkv, &encoders).unwrap();
        assert!(mkv_args.windows(2).any(|w| w == ["-c:v", "copy"]));
        assert!(mkv_args.windows(2).any(|w| w == ["-c:a", "copy"]));

        let mov_args = build_codec_args(&h264_probe, MediaOutputFormat::Mov, &encoders).unwrap();
        assert!(mov_args.windows(2).any(|w| w == ["-c:v", "copy"]));
        assert!(mov_args
            .windows(2)
            .any(|w| w == ["-movflags", "+faststart"]));

        let webm_args = build_codec_args(&h264_probe, MediaOutputFormat::Webm, &encoders).unwrap();
        assert!(webm_args.windows(2).any(|w| w == ["-c:v", "libvpx-vp9"]));
        assert!(webm_args.windows(2).any(|w| w == ["-cpu-used", "4"]));
        assert!(webm_args.windows(2).any(|w| w == ["-c:a", "libopus"]));

        let audio_probe = ProbeInfo {
            duration_secs: Some(30.0),
            has_video: false,
            has_audio: true,
            video_codec: None,
            audio_codec: Some("mp3".to_string()),
        };

        let flac_args = build_codec_args(&audio_probe, MediaOutputFormat::Flac, &encoders).unwrap();
        assert!(flac_args.contains(&"-vn".to_string()));
        assert!(flac_args.windows(2).any(|w| w == ["-c:a", "flac"]));

        let ogg_args = build_codec_args(&audio_probe, MediaOutputFormat::Ogg, &encoders).unwrap();
        assert!(ogg_args.windows(2).any(|w| w == ["-c:a", "libopus"]));
    }

    #[test]
    fn parses_ffmpeg_progress_and_computes_percent() {
        assert_eq!(
            parse_ffmpeg_progress_us("out_time_us=15000000"),
            Some(15_000_000)
        );
        assert_eq!(
            parse_ffmpeg_progress_us("out_time_ms=5000000"),
            Some(5_000_000)
        );
        assert_eq!(parse_ffmpeg_progress_us("out_time_us=N/A"), None);
        assert_eq!(parse_ffmpeg_progress_us("frame=120"), None);

        let pct = compute_progress_percent(15_000_000, Some(30.0)).unwrap();
        assert!((pct - 50.0).abs() < 0.01);
        assert_eq!(compute_progress_percent(40_000_000, Some(30.0)), Some(99.9));
        assert_eq!(compute_progress_percent(1_000_000, None), None);
    }

    #[test]
    fn picks_lgpl_and_gpl_encoders() {
        let list = "\
 V..... h264_mf              H264 via MediaFoundation (codec h264)
 V....D libvpx-vp9           libvpx VP9
 A....D libopus              libopus Opus
 A....D libvorbis            libvorbis
";
        assert_eq!(pick_h264_encoder(list), Some("h264_mf"));
        assert_eq!(pick_webm_video_encoder(list), Some("libvpx-vp9"));
        assert_eq!(pick_ogg_audio_encoder(list), Some("libopus"));

        let gpl_list = " V....D libx264              libx264 H.264\n V..... h264_mf\n";
        assert_eq!(pick_h264_encoder(gpl_list), Some("libx264"));
        assert_eq!(pick_h264_encoder(" A..... aac  AAC\n"), None);
    }
}
