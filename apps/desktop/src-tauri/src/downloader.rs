use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex;

use crate::engine::{resolve_engine_paths, EnginePaths};
use crate::validator::{resolve_unique_destination, validate_youtube_url};

#[cfg(windows)]
mod job_object {
    use std::mem;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub struct JobObject {
        raw: isize,
    }

    impl JobObject {
        pub fn new() -> Result<Self, String> {
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return Err(format!(
                        "Gagal membuat Windows Job Object: {}",
                        std::io::Error::last_os_error()
                    ));
                }

                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

                let ok = SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if ok == 0 {
                    let err = std::io::Error::last_os_error();
                    CloseHandle(handle);
                    return Err(format!("Gagal mengonfigurasi Job Object: {err}"));
                }

                Ok(Self {
                    raw: handle as isize,
                })
            }
        }

        pub fn assign_process(&self, process_handle: HANDLE) -> Result<(), String> {
            unsafe {
                let ok = AssignProcessToJobObject(self.raw as HANDLE, process_handle);
                if ok == 0 {
                    return Err(format!(
                        "Gagal mengikat child process ke Job Object: {}",
                        std::io::Error::last_os_error()
                    ));
                }
                Ok(())
            }
        }

        pub fn terminate(&self) {
            unsafe {
                let _ = TerminateJobObject(self.raw as HANDLE, 1);
            }
        }
    }

    impl Drop for JobObject {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.raw as HANDLE);
            }
        }
    }
}

#[cfg(not(windows))]
mod job_object {
    use std::ffi::c_void;

    pub struct JobObject;

    impl JobObject {
        pub fn new() -> Result<Self, String> {
            Ok(Self)
        }

        pub fn assign_process(&self, _process_handle: *mut c_void) -> Result<(), String> {
            Ok(())
        }

        pub fn terminate(&self) {}
    }
}

pub(crate) use job_object::JobObject;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DownloadFormat {
    Mp3,
    Mp4,
}

impl DownloadFormat {
    fn ext(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Mp4 => "mp4",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DownloadProgress {
    pub stage: String,
    pub percent: Option<f32>,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub message: String,
    pub output_path: Option<String>,
}

struct ActiveJob {
    cancelled: Arc<AtomicBool>,
    job: Arc<JobObject>,
}

#[derive(Default)]
pub struct DownloadState {
    active: Mutex<Option<ActiveJob>>,
}

#[derive(Deserialize)]
struct VideoMetadata {
    id: Option<String>,
    title: Option<String>,
    #[serde(rename = "_type")]
    item_type: Option<String>,
    extractor_key: Option<String>,
    is_live: Option<bool>,
    live_status: Option<String>,
    drm: Option<serde_json::Value>,
    has_drm: Option<bool>,
}

fn emit_download_progress(
    app: &AppHandle,
    stage: &str,
    percent: Option<f32>,
    speed: Option<String>,
    eta: Option<String>,
    message: &str,
    output_path: Option<String>,
) {
    let _ = app.emit(
        "download-progress",
        DownloadProgress {
            stage: stage.to_string(),
            percent,
            speed,
            eta,
            message: message.to_string(),
            output_path,
        },
    );
}

pub(crate) fn configure_command(exe: &Path, args: &[String]) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    cmd
}

pub(crate) fn attach_child_to_job(
    child: &tokio::process::Child,
    job: &JobObject,
) -> Result<(), String> {
    #[cfg(windows)]
    if let Some(handle) = child.raw_handle() {
        job.assign_process(handle)?;
    }
    #[cfg(not(windows))]
    let _ = (child, job);
    Ok(())
}

pub fn parse_progress_line(line: &str) -> Option<(Option<f32>, Option<String>, Option<String>)> {
    let payload = line.strip_prefix("UNDUHIN_PROG|")?;
    let mut parts = payload.splitn(3, '|');
    let pct_str = parts.next()?.trim().trim_end_matches('%');
    let speed_raw = parts.next().unwrap_or("").trim();
    let eta_raw = parts.next().unwrap_or("").trim();

    let percent = pct_str.parse::<f32>().ok().map(|v| v.clamp(0.0, 100.0));
    let speed = if speed_raw.is_empty() || speed_raw == "NA" || speed_raw == "Unknown" {
        None
    } else {
        Some(speed_raw.to_string())
    };
    let eta = if eta_raw.is_empty() || eta_raw == "NA" || eta_raw == "Unknown" {
        None
    } else {
        Some(eta_raw.to_string())
    };

    Some((percent, speed, eta))
}

fn map_ytdlp_error(stderr: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("drm") || lower.contains("protected") {
        return "Video dilindungi DRM sehingga tidak dapat diunduh.".to_string();
    }
    if lower.contains("live") || lower.contains("upcoming") {
        return "Siaran langsung (live) atau premiere mendatang tidak didukung.".to_string();
    }
    if lower.contains("private video") || lower.contains("video unavailable") {
        return "Video bersifat pribadi atau tidak tersedia.".to_string();
    }
    if lower.contains("sign in") || lower.contains("age-restricted") {
        return "Video memerlukan login atau verifikasi usia dan tidak didukung tanpa cookie."
            .to_string();
    }
    let last_line = stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("Proses yt-dlp gagal.");
    format!("Gagal memproses video: {last_line}")
}

fn common_ytdlp_hardening_args(paths: &EnginePaths) -> Vec<String> {
    vec![
        "--use-extractors".to_string(),
        "youtube".to_string(),
        "--no-playlist".to_string(),
        "--ignore-config".to_string(),
        "--no-cookies-from-browser".to_string(),
        "--no-js-runtimes".to_string(),
        "--js-runtimes".to_string(),
        format!("deno:{}", paths.deno.display()),
    ]
}

async fn inspect_video(
    paths: &EnginePaths,
    clean_url: &str,
    job: &Arc<JobObject>,
    cancelled: &Arc<AtomicBool>,
) -> Result<(String, String), String> {
    let mut args = common_ytdlp_hardening_args(paths);
    args.extend([
        "--dump-single-json".to_string(),
        "--no-download".to_string(),
        "--".to_string(),
        clean_url.to_string(),
    ]);

    let mut cmd = configure_command(&paths.yt_dlp, &args);
    let child = cmd
        .spawn()
        .map_err(|e| format!("Gagal menjalankan yt-dlp: {e}"))?;
    attach_child_to_job(&child, job)?;

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Gagal menunggu hasil inspeksi video: {e}"))?;

    if cancelled.load(Ordering::SeqCst) {
        return Err("Unduhan dibatalkan oleh pengguna.".to_string());
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(map_ytdlp_error(&stderr));
    }

    let meta: VideoMetadata = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Metadata video tidak dapat dibaca: {e}"))?;

    if meta.item_type.as_deref() == Some("playlist") {
        return Err("Playlist tidak didukung; masukkan URL satu video.".to_string());
    }
    if let Some(ext_key) = meta.extractor_key.as_deref() {
        if !ext_key.eq_ignore_ascii_case("youtube") {
            return Err("Sumber video bukan YouTube yang terverifikasi.".to_string());
        }
    }
    if meta.is_live == Some(true)
        || matches!(meta.live_status.as_deref(), Some("is_live" | "is_upcoming"))
    {
        return Err("Siaran langsung (live) atau premiere mendatang tidak didukung.".to_string());
    }
    let has_drm = meta.has_drm == Some(true)
        || matches!(
            meta.drm,
            Some(serde_json::Value::Bool(true) | serde_json::Value::String(_))
        );
    if has_drm {
        return Err("Video dilindungi DRM sehingga tidak dapat diunduh.".to_string());
    }

    let id = meta.id.unwrap_or_else(|| "video".to_string());
    let title = meta
        .title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| id.clone());
    Ok((id, title))
}

pub(crate) async fn cleanup_staging_with_retry(staging_dir: &Path) {
    for _ in 0..12 {
        match tokio::fs::remove_dir_all(staging_dir).await {
            Ok(()) => return,
            Err(_) if !staging_dir.exists() => return,
            Err(_) => tokio::time::sleep(Duration::from_millis(120)).await,
        }
    }
}

async fn find_staged_media(staging_dir: &Path, expected_ext: &str) -> Result<PathBuf, String> {
    let mut entries = tokio::fs::read_dir(staging_dir)
        .await
        .map_err(|e| format!("Gagal membaca folder staging: {e}"))?;
    let mut matches = Vec::new();

    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|e| format!("Gagal memindai folder staging: {e}"))?
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext_ok = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(expected_ext));
        if ext_ok {
            matches.push(path);
        }
    }

    match matches.len() {
        0 => Err(format!(
            "File hasil konversi .{expected_ext} tidak ditemukan di staging."
        )),
        1 => Ok(matches.remove(0)),
        _ => Err("Ditemukan lebih dari satu file media tak terduga di staging.".to_string()),
    }
}

pub(crate) async fn move_to_downloads(src: &Path, dest: &Path) -> Result<(), String> {
    if tokio::fs::rename(src, dest).await.is_ok() {
        return Ok(());
    }
    tokio::fs::copy(src, dest)
        .await
        .map_err(|e| format!("Gagal menyalin hasil ke Downloads: {e}"))?;
    let _ = tokio::fs::remove_file(src).await;
    Ok(())
}

pub async fn run_download(
    app: &AppHandle,
    state: &DownloadState,
    raw_url: String,
    format: DownloadFormat,
) -> Result<String, String> {
    let clean_url = validate_youtube_url(&raw_url)?;
    let paths = resolve_engine_paths(app)?;
    if !paths.yt_dlp.is_file()
        || !paths.ffmpeg.is_file()
        || !paths.ffprobe.is_file()
        || !paths.deno.is_file()
    {
        return Err("Engine belum siap. Tunggu setup selesai atau klik Update Engine.".to_string());
    }

    let cancelled = Arc::new(AtomicBool::new(false));
    let job = Arc::new(JobObject::new()?);

    {
        let mut guard = state.active.lock().await;
        if guard.is_some() {
            return Err("Masih ada unduhan yang sedang berjalan.".to_string());
        }
        *guard = Some(ActiveJob {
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

    let result = execute_staged_download(
        app,
        &paths,
        &clean_url,
        format,
        &staging_dir,
        &job,
        &cancelled,
    )
    .await;

    // Ensure any lingering child processes in the job tree are terminated before cleanup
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
        emit_download_progress(app, stage, None, None, None, err_msg, None);
    }

    result
}

async fn execute_staged_download(
    app: &AppHandle,
    paths: &EnginePaths,
    clean_url: &str,
    format: DownloadFormat,
    staging_dir: &Path,
    job: &Arc<JobObject>,
    cancelled: &Arc<AtomicBool>,
) -> Result<String, String> {
    tokio::fs::create_dir_all(staging_dir)
        .await
        .map_err(|e| format!("Gagal membuat folder staging: {e}"))?;

    emit_download_progress(
        app,
        "inspecting",
        None,
        None,
        None,
        "Memeriksa metadata video...",
        None,
    );

    let (_id, title) = inspect_video(paths, clean_url, job, cancelled).await?;

    let mut args = common_ytdlp_hardening_args(paths);
    args.extend([
        "--ffmpeg-location".to_string(),
        paths.bin_dir.to_string_lossy().into_owned(),
        "--match-filter".to_string(),
        "!is_live & !is_upcoming".to_string(),
        "--newline".to_string(),
        "--progress-template".to_string(),
        "download:UNDUHIN_PROG|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s".to_string(),
        "--progress-template".to_string(),
        "postprocess:UNDUHIN_POST|%(progress.status)s".to_string(),
        "-P".to_string(),
        staging_dir.to_string_lossy().into_owned(),
        "-o".to_string(),
        "%(id)s.%(ext)s".to_string(),
    ]);

    match format {
        DownloadFormat::Mp3 => {
            args.extend([
                "-x".to_string(),
                "--audio-format".to_string(),
                "mp3".to_string(),
                "--audio-quality".to_string(),
                "0".to_string(),
            ]);
        }
        DownloadFormat::Mp4 => {
            args.extend([
                "-f".to_string(),
                "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b".to_string(),
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ]);
        }
    }

    args.push("--".to_string());
    args.push(clean_url.to_string());

    emit_download_progress(
        app,
        "downloading",
        Some(0.0),
        None,
        None,
        &format!("Mengunduh \"{title}\"..."),
        None,
    );

    let mut cmd = configure_command(&paths.yt_dlp, &args);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Gagal memulai unduhan: {e}"))?;
    attach_child_to_job(&child, job)?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Gagal membaca stdout yt-dlp.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Gagal membaca stderr yt-dlp.".to_string())?;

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
    while let Ok(Some(line)) = stdout_lines.next_line().await {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        if let Some((percent, speed, eta)) = parse_progress_line(&line) {
            emit_download_progress(
                app,
                "downloading",
                percent,
                speed,
                eta,
                &format!("Mengunduh \"{title}\"..."),
                None,
            );
        } else if line.starts_with("UNDUHIN_POST|") {
            emit_download_progress(
                app,
                "postprocessing",
                Some(100.0),
                None,
                None,
                "Mengonversi media dengan FFmpeg...",
                None,
            );
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Gagal menunggu proses unduhan: {e}"))?;
    let stderr_text = stderr_task.await.unwrap_or_default();

    if cancelled.load(Ordering::SeqCst) {
        return Err("Unduhan dibatalkan oleh pengguna.".to_string());
    }
    if !status.success() {
        return Err(map_ytdlp_error(&stderr_text));
    }

    emit_download_progress(
        app,
        "finalizing",
        Some(100.0),
        None,
        None,
        "Memindahkan file ke folder Downloads...",
        None,
    );

    let staged_file = find_staged_media(staging_dir, format.ext()).await?;
    let downloads_dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("Gagal mengakses folder Downloads: {e}"))?;
    tokio::fs::create_dir_all(&downloads_dir)
        .await
        .map_err(|e| format!("Gagal menyiapkan folder Downloads: {e}"))?;

    let dest = resolve_unique_destination(&downloads_dir, &title, format.ext())?;
    move_to_downloads(&staged_file, &dest).await?;

    let dest_str = dest.to_string_lossy().into_owned();
    emit_download_progress(
        app,
        "done",
        Some(100.0),
        None,
        None,
        "Unduhan selesai.",
        Some(dest_str.clone()),
    );

    Ok(dest_str)
}

pub async fn cancel_active_download(state: &DownloadState) -> Result<bool, String> {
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

    #[test]
    fn parses_ytdlp_progress_template_lines() {
        let (pct, spd, eta) = parse_progress_line("UNDUHIN_PROG| 42.5%|  3.25MiB/s|00:12").unwrap();
        assert_eq!(pct, Some(42.5));
        assert_eq!(spd.as_deref(), Some("3.25MiB/s"));
        assert_eq!(eta.as_deref(), Some("00:12"));

        let (pct2, spd2, eta2) = parse_progress_line("UNDUHIN_PROG|NA|Unknown|NA").unwrap();
        assert_eq!(pct2, None);
        assert_eq!(spd2, None);
        assert_eq!(eta2, None);

        assert!(parse_progress_line("[download] Destination: foo.mp4").is_none());
    }
}
