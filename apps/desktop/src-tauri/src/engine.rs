use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

pub const YTDLP_BIN_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
pub const YTDLP_SUM_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";

pub const FFMPEG_ZIP_URL: &str =
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-lgpl-shared.zip";
pub const FFMPEG_SUM_URL: &str =
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/checksums.sha256";
const FFMPEG_ASSET_NAME: &str = "ffmpeg-master-latest-win64-lgpl-shared.zip";

pub const DENO_ZIP_URL: &str =
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";
pub const DENO_SUM_URL: &str =
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip.sha256sum";

#[derive(Clone, Debug)]
pub struct EnginePaths {
    pub bin_dir: PathBuf,
    pub yt_dlp: PathBuf,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub deno: PathBuf,
    pub manifest: PathBuf,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EngineManifest {
    pub yt_dlp_sha256: Option<String>,
    pub deno_sha256: Option<String>,
    pub ffmpeg_sha256: Option<String>,
    #[serde(default)]
    pub ffmpeg_dlls: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EngineScope {
    Media,
    Youtube,
    Installed,
}

#[derive(Clone, Debug, Serialize)]
pub struct EngineStatus {
    pub ready: bool,
    pub media_ready: bool,
    pub youtube_ready: bool,
    pub yt_dlp: bool,
    pub ffmpeg: bool,
    pub ffprobe: bool,
    pub deno: bool,
    pub bin_dir: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct EngineUpdateCheck {
    pub has_installed_engines: bool,
    pub up_to_date: bool,
    pub outdated_components: Vec<String>,
    pub checked_components: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct EngineSetupProgress {
    pub component: String,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub step_index: u8,
    pub total_steps: u8,
    pub message: String,
}

pub struct EngineUpdateState {
    pub updating: Arc<AtomicBool>,
}

impl Default for EngineUpdateState {
    fn default() -> Self {
        Self {
            updating: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct InstalledFlags {
    pub yt_dlp: bool,
    pub deno: bool,
    pub media: bool,
}

#[derive(Clone, Debug, Default)]
pub struct RemoteHashes {
    pub yt_dlp: Option<String>,
    pub deno: Option<String>,
    pub ffmpeg: Option<String>,
}

pub fn resolve_engine_paths(app: &AppHandle) -> Result<EnginePaths, String> {
    let base = app
        .path()
        .app_local_data_dir()
        .map_err(|e| format!("Gagal membaca direktori data lokal: {e}"))?;
    let bin_dir = base.join("bin");
    Ok(EnginePaths {
        yt_dlp: bin_dir.join("yt-dlp.exe"),
        ffmpeg: bin_dir.join("ffmpeg.exe"),
        ffprobe: bin_dir.join("ffprobe.exe"),
        deno: bin_dir.join("deno.exe"),
        manifest: bin_dir.join("engine-state.json"),
        bin_dir,
    })
}

pub fn load_manifest(path: &Path) -> EngineManifest {
    let Ok(raw) = fs::read_to_string(path) else {
        return EngineManifest::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_manifest(path: &Path, manifest: &EngineManifest) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Gagal membuat folder manifest engine: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_string_pretty(manifest)
        .map_err(|e| format!("Gagal serialisasi manifest engine: {e}"))?;
    fs::write(&tmp, data).map_err(|e| format!("Gagal menulis manifest engine: {e}"))?;
    replace_file_atomic(&tmp, path)
}

fn check_media_ready(paths: &EnginePaths, manifest: &EngineManifest) -> bool {
    if !paths.ffmpeg.is_file() || !paths.ffprobe.is_file() {
        return false;
    }
    if manifest.ffmpeg_sha256.is_some() {
        if manifest.ffmpeg_dlls.is_empty() {
            return false;
        }
        return manifest
            .ffmpeg_dlls
            .iter()
            .all(|dll| paths.bin_dir.join(dll).is_file());
    }
    // Legacy static install without manifest remains usable until updated
    true
}

pub fn get_engine_status(app: &AppHandle) -> Result<EngineStatus, String> {
    let paths = resolve_engine_paths(app)?;
    let manifest = load_manifest(&paths.manifest);
    let yt_dlp = paths.yt_dlp.is_file();
    let ffmpeg = paths.ffmpeg.is_file();
    let ffprobe = paths.ffprobe.is_file();
    let deno = paths.deno.is_file();
    let media_ready = check_media_ready(&paths, &manifest);
    let youtube_ready = yt_dlp && deno && media_ready;

    Ok(EngineStatus {
        ready: youtube_ready,
        media_ready,
        youtube_ready,
        yt_dlp,
        ffmpeg,
        ffprobe,
        deno,
        bin_dir: paths.bin_dir.to_string_lossy().into_owned(),
    })
}

fn is_hex_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn parse_gnu_sha256(content: &str, asset_name: &str) -> Result<String, String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let Some(hash_raw) = parts.next() else {
            continue;
        };
        let Some(name_raw) = parts.next() else {
            continue;
        };
        let name = name_raw
            .trim()
            .trim_start_matches('*')
            .trim_start_matches("./");
        if name == asset_name && is_hex_sha256(hash_raw) {
            return Ok(hash_raw.to_ascii_lowercase());
        }
    }
    Err(format!(
        "Checksum SHA-256 untuk '{asset_name}' tidak ditemukan pada manifest resmi."
    ))
}

pub fn parse_deno_sha256(content: &str) -> Result<String, String> {
    let mut saw_algo = false;
    let mut is_sha256_algo = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some((key, val)) = trimmed.split_once(':') {
            let k = key.trim().to_ascii_lowercase();
            let v = val.trim();
            if k == "algorithm" {
                saw_algo = true;
                is_sha256_algo = v.eq_ignore_ascii_case("sha256");
            } else if k == "hash" && (!saw_algo || is_sha256_algo) && is_hex_sha256(v) {
                return Ok(v.to_ascii_lowercase());
            }
        }
    }

    if let Some(first_token) = content.split_whitespace().next() {
        if is_hex_sha256(first_token) {
            return Ok(first_token.to_ascii_lowercase());
        }
    }

    Err("Gagal mem-parsing checksum SHA-256 resmi Deno.".to_string())
}

pub fn compute_outdated_components(
    installed: InstalledFlags,
    manifest: &EngineManifest,
    remote: &RemoteHashes,
) -> Vec<String> {
    let mut outdated = Vec::new();
    if installed.yt_dlp {
        if let Some(ref remote_hash) = remote.yt_dlp {
            if manifest.yt_dlp_sha256.as_deref() != Some(remote_hash.as_str()) {
                outdated.push("yt-dlp".to_string());
            }
        }
    }
    if installed.deno {
        if let Some(ref remote_hash) = remote.deno {
            if manifest.deno_sha256.as_deref() != Some(remote_hash.as_str()) {
                outdated.push("Deno".to_string());
            }
        }
    }
    if installed.media {
        if let Some(ref remote_hash) = remote.ffmpeg {
            if manifest.ffmpeg_sha256.as_deref() != Some(remote_hash.as_str()) {
                outdated.push("FFmpeg (LGPL)".to_string());
            }
        }
    }
    outdated
}

struct ProgressPayload<'a> {
    component: &'a str,
    stage: &'a str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    step_index: u8,
    total_steps: u8,
    message: &'a str,
}

fn emit_progress(app: &AppHandle, payload: ProgressPayload<'_>) {
    let _ = app.emit(
        "engine-setup-progress",
        EngineSetupProgress {
            component: payload.component.to_string(),
            stage: payload.stage.to_string(),
            downloaded_bytes: payload.downloaded_bytes,
            total_bytes: payload.total_bytes,
            step_index: payload.step_index,
            total_steps: payload.total_steps,
            message: payload.message.to_string(),
        },
    );
}

fn build_http_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .user_agent("unduhin/0.1.0")
        .build()
        .map_err(|e| format!("Gagal inisialisasi HTTP client: {e}"))
}

async fn fetch_ytdlp_hash(client: &Client) -> Result<String, String> {
    let text = client
        .get(YTDLP_SUM_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Gagal mengambil SHA2-256SUMS yt-dlp: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Gagal membaca SHA2-256SUMS yt-dlp: {e}"))?;
    parse_gnu_sha256(&text, "yt-dlp.exe")
}

async fn fetch_deno_hash(client: &Client) -> Result<String, String> {
    let text = client
        .get(DENO_SUM_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Gagal mengambil checksum Deno: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Gagal membaca checksum Deno: {e}"))?;
    parse_deno_sha256(&text)
}

async fn fetch_ffmpeg_hash(client: &Client) -> Result<String, String> {
    let text = client
        .get(FFMPEG_SUM_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Gagal mengambil checksums.sha256 FFmpeg: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Gagal membaca checksums.sha256 FFmpeg: {e}"))?;
    parse_gnu_sha256(&text, FFMPEG_ASSET_NAME)
}

#[allow(clippy::too_many_arguments)]
async fn download_and_verify(
    client: &Client,
    app: &AppHandle,
    component: &str,
    step_index: u8,
    total_steps: u8,
    url: &str,
    expected_sha256: &str,
    dest_tmp: &Path,
) -> Result<(), String> {
    emit_progress(
        app,
        ProgressPayload {
            component,
            stage: "downloading",
            downloaded_bytes: 0,
            total_bytes: None,
            step_index,
            total_steps,
            message: &format!("Mengunduh {component}..."),
        },
    );

    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Gagal mengunduh {component}: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Server menolak unduhan {component} (HTTP {}).",
            resp.status()
        ));
    }

    let total_bytes = resp.content_length();
    let mut file = tokio::fs::File::create(dest_tmp)
        .await
        .map_err(|e| format!("Gagal membuat file sementara {component}: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Koneksi terputus saat mengunduh {component}: {e}"))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Gagal menulis file sementara {component}: {e}"))?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;

        if last_emit.elapsed() >= Duration::from_millis(120) {
            emit_progress(
                app,
                ProgressPayload {
                    component,
                    stage: "downloading",
                    downloaded_bytes: downloaded,
                    total_bytes,
                    step_index,
                    total_steps,
                    message: &format!("Mengunduh {component}..."),
                },
            );
            last_emit = Instant::now();
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("Gagal menyimpan file {component}: {e}"))?;
    drop(file);

    emit_progress(
        app,
        ProgressPayload {
            component,
            stage: "verifying",
            downloaded_bytes: downloaded,
            total_bytes,
            step_index,
            total_steps,
            message: &format!("Memverifikasi SHA-256 {component}..."),
        },
    );

    let actual_hex = hex::encode(hasher.finalize());
    if actual_hex != expected_sha256.to_ascii_lowercase() {
        let _ = tokio::fs::remove_file(dest_tmp).await;
        return Err(format!(
            "Verifikasi SHA-256 {component} gagal (diharapkan {expected_sha256}, didapat {actual_hex})."
        ));
    }

    Ok(())
}

fn replace_file_atomic(tmp_path: &Path, final_path: &Path) -> Result<(), String> {
    if final_path.exists() {
        fs::remove_file(final_path).map_err(|e| {
            format!(
                "Gagal mengganti {} (tutup proses yang memakai file ini): {e}",
                final_path.display()
            )
        })?;
    }
    fs::rename(tmp_path, final_path)
        .map_err(|e| format!("Gagal memindahkan {}: {e}", final_path.display()))
}

fn extract_zip_binaries(
    zip_path: &Path,
    bin_dir: &Path,
    targets: &[&str],
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let file = File::open(zip_path).map_err(|e| format!("Gagal membuka arsip ZIP: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Arsip ZIP tidak valid: {e}"))?;

    let mut extracted: HashMap<String, (PathBuf, PathBuf)> = HashMap::new();

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Gagal membaca entri ZIP: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(safe_rel) = entry.enclosed_name() else {
            continue;
        };
        let Some(file_name) = safe_rel.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !targets.contains(&file_name) {
            continue;
        }

        let tmp_out = bin_dir.join(format!("{file_name}.extract.tmp"));
        let final_out = bin_dir.join(file_name);
        let mut out_file =
            File::create(&tmp_out).map_err(|e| format!("Gagal membuat {file_name}: {e}"))?;
        io::copy(&mut entry, &mut out_file)
            .map_err(|e| format!("Gagal mengekstrak {file_name}: {e}"))?;
        extracted.insert(file_name.to_string(), (tmp_out, final_out));
    }

    for target in targets {
        if !extracted.contains_key(*target) {
            for (tmp, _) in extracted.values() {
                let _ = fs::remove_file(tmp);
            }
            return Err(format!("Biner '{target}' tidak ditemukan di dalam arsip."));
        }
    }

    Ok(extracted.into_values().collect())
}

pub type ExtractedBinaries = (Vec<(PathBuf, PathBuf)>, Vec<String>);

pub fn extract_ffmpeg_shared_zip(
    zip_path: &Path,
    bin_dir: &Path,
) -> Result<ExtractedBinaries, String> {
    let file = File::open(zip_path).map_err(|e| format!("Gagal membuka arsip ZIP: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Arsip ZIP tidak valid: {e}"))?;

    let mut extracted: HashMap<String, (PathBuf, PathBuf)> = HashMap::new();
    let mut dll_names: Vec<String> = Vec::new();

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Gagal membaca entri ZIP: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(safe_rel) = entry.enclosed_name() else {
            continue;
        };
        let in_bin_dir = safe_rel
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("bin"));
        if !in_bin_dir {
            continue;
        }
        let Some(file_name) = safe_rel.file_name().and_then(|n| n.to_str()) else {
            continue;
        };

        let lower = file_name.to_ascii_lowercase();
        let is_target = lower == "ffmpeg.exe" || lower == "ffprobe.exe" || lower.ends_with(".dll");
        if !is_target {
            continue;
        }

        let tmp_out = bin_dir.join(format!("{file_name}.extract.tmp"));
        let final_out = bin_dir.join(file_name);
        let mut out_file =
            File::create(&tmp_out).map_err(|e| format!("Gagal membuat {file_name}: {e}"))?;
        if let Err(err) = io::copy(&mut entry, &mut out_file) {
            let _ = fs::remove_file(&tmp_out);
            for (tmp, _) in extracted.values() {
                let _ = fs::remove_file(tmp);
            }
            return Err(format!("Gagal mengekstrak {file_name}: {err}"));
        }

        if lower.ends_with(".dll") {
            dll_names.push(file_name.to_string());
        }
        extracted.insert(lower, (tmp_out, final_out));
    }

    if !extracted.contains_key("ffmpeg.exe")
        || !extracted.contains_key("ffprobe.exe")
        || dll_names.is_empty()
    {
        for (tmp, _) in extracted.values() {
            let _ = fs::remove_file(tmp);
        }
        return Err(
            "Arsip FFmpeg shared tidak lengkap (ffmpeg.exe/ffprobe.exe/DLL tidak ditemukan)."
                .to_string(),
        );
    }

    dll_names.sort();
    dll_names.dedup();
    Ok((extracted.into_values().collect(), dll_names))
}

pub fn cleanup_stale_dlls(bin_dir: &Path, keep_dlls: &[String]) {
    let Ok(entries) = fs::read_dir(bin_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".dll") {
            continue;
        }
        let keep = keep_dlls.iter().any(|k| k.eq_ignore_ascii_case(name));
        if !keep {
            let _ = fs::remove_file(&path);
        }
    }
}

pub async fn check_for_engine_updates(app: &AppHandle) -> Result<EngineUpdateCheck, String> {
    let paths = resolve_engine_paths(app)?;
    let manifest = load_manifest(&paths.manifest);
    let installed = InstalledFlags {
        yt_dlp: paths.yt_dlp.is_file(),
        deno: paths.deno.is_file(),
        media: paths.ffmpeg.is_file() && paths.ffprobe.is_file(),
    };

    if !installed.yt_dlp && !installed.deno && !installed.media {
        return Ok(EngineUpdateCheck {
            has_installed_engines: false,
            up_to_date: false,
            outdated_components: Vec::new(),
            checked_components: Vec::new(),
        });
    }

    let client = build_http_client()?;
    let mut remote = RemoteHashes::default();
    let mut checked = Vec::new();

    if installed.yt_dlp {
        remote.yt_dlp = Some(fetch_ytdlp_hash(&client).await?);
        checked.push("yt-dlp".to_string());
    }
    if installed.deno {
        remote.deno = Some(fetch_deno_hash(&client).await?);
        checked.push("Deno".to_string());
    }
    if installed.media {
        remote.ffmpeg = Some(fetch_ffmpeg_hash(&client).await?);
        checked.push("FFmpeg (LGPL)".to_string());
    }

    let outdated = compute_outdated_components(installed, &manifest, &remote);
    let up_to_date = outdated.is_empty();

    Ok(EngineUpdateCheck {
        has_installed_engines: true,
        up_to_date,
        outdated_components: outdated,
        checked_components: checked,
    })
}

pub async fn update_all_engines(
    app: &AppHandle,
    state: &EngineUpdateState,
    scope: EngineScope,
) -> Result<EngineStatus, String> {
    if state
        .updating
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Pembaruan engine sedang berjalan.".to_string());
    }

    let result = update_engines_inner(app, scope).await;
    state.updating.store(false, Ordering::SeqCst);
    result
}

async fn update_engines_inner(app: &AppHandle, scope: EngineScope) -> Result<EngineStatus, String> {
    let paths = resolve_engine_paths(app)?;
    tokio::fs::create_dir_all(&paths.bin_dir)
        .await
        .map_err(|e| format!("Gagal membuat folder bin: {e}"))?;

    let mut manifest = load_manifest(&paths.manifest);
    let media_installed = check_media_ready(&paths, &manifest);

    let (want_ytdlp, want_deno, want_ffmpeg) = match scope {
        EngineScope::Media => (false, false, true),
        EngineScope::Youtube => (true, true, true),
        EngineScope::Installed => (
            paths.yt_dlp.is_file(),
            paths.deno.is_file(),
            paths.ffmpeg.is_file() && paths.ffprobe.is_file(),
        ),
    };

    if !want_ytdlp && !want_deno && !want_ffmpeg {
        return get_engine_status(app);
    }

    let client = build_http_client()?;

    emit_progress(
        app,
        ProgressPayload {
            component: "Checksum",
            stage: "verifying",
            downloaded_bytes: 0,
            total_bytes: None,
            step_index: 1,
            total_steps: 1,
            message: "Memeriksa checksum SHA-256 resmi...",
        },
    );

    let ytdlp_remote = if want_ytdlp {
        Some(fetch_ytdlp_hash(&client).await?)
    } else {
        None
    };
    let deno_remote = if want_deno {
        Some(fetch_deno_hash(&client).await?)
    } else {
        None
    };
    let ffmpeg_remote = if want_ffmpeg {
        Some(fetch_ffmpeg_hash(&client).await?)
    } else {
        None
    };

    let need_ytdlp = ytdlp_remote.as_ref().is_some_and(|h| {
        !paths.yt_dlp.is_file() || manifest.yt_dlp_sha256.as_deref() != Some(h.as_str())
    });
    let need_deno = deno_remote.as_ref().is_some_and(|h| {
        !paths.deno.is_file() || manifest.deno_sha256.as_deref() != Some(h.as_str())
    });
    let need_ffmpeg = ffmpeg_remote
        .as_ref()
        .is_some_and(|h| !media_installed || manifest.ffmpeg_sha256.as_deref() != Some(h.as_str()));

    let total_steps = u8::from(need_ytdlp) + u8::from(need_deno) + u8::from(need_ffmpeg);
    if total_steps == 0 {
        emit_progress(
            app,
            ProgressPayload {
                component: "Engine",
                stage: "done",
                downloaded_bytes: 100,
                total_bytes: Some(100),
                step_index: 1,
                total_steps: 1,
                message: "Semua komponen sudah versi terbaru.",
            },
        );
        return get_engine_status(app);
    }

    let mut step: u8 = 0;

    if need_ytdlp {
        step += 1;
        let expected = ytdlp_remote.as_deref().unwrap_or_default();
        let ytdlp_tmp = paths.bin_dir.join("yt-dlp.exe.tmp");
        download_and_verify(
            &client,
            app,
            "yt-dlp",
            step,
            total_steps,
            YTDLP_BIN_URL,
            expected,
            &ytdlp_tmp,
        )
        .await?;
        replace_file_atomic(&ytdlp_tmp, &paths.yt_dlp)?;
        manifest.yt_dlp_sha256 = Some(expected.to_string());
        save_manifest(&paths.manifest, &manifest)?;
    }

    if need_deno {
        step += 1;
        let expected = deno_remote.as_deref().unwrap_or_default();
        let deno_zip_tmp = paths.bin_dir.join("deno.zip.tmp");
        download_and_verify(
            &client,
            app,
            "Deno",
            step,
            total_steps,
            DENO_ZIP_URL,
            expected,
            &deno_zip_tmp,
        )
        .await?;

        emit_progress(
            app,
            ProgressPayload {
                component: "Deno",
                stage: "extracting",
                downloaded_bytes: 0,
                total_bytes: None,
                step_index: step,
                total_steps,
                message: "Mengekstrak deno.exe...",
            },
        );
        let bin_dir_clone = paths.bin_dir.clone();
        let deno_zip_clone = deno_zip_tmp.clone();
        let deno_extracted = tokio::task::spawn_blocking(move || {
            let res = extract_zip_binaries(&deno_zip_clone, &bin_dir_clone, &["deno.exe"]);
            let _ = fs::remove_file(&deno_zip_clone);
            res
        })
        .await
        .map_err(|e| format!("Task ekstraksi Deno gagal: {e}"))??;
        for (tmp, final_path) in deno_extracted {
            replace_file_atomic(&tmp, &final_path)?;
        }
        manifest.deno_sha256 = Some(expected.to_string());
        save_manifest(&paths.manifest, &manifest)?;
    }

    if need_ffmpeg {
        step += 1;
        let expected = ffmpeg_remote.as_deref().unwrap_or_default();
        let ffmpeg_zip_tmp = paths.bin_dir.join("ffmpeg-lgpl-shared.zip.tmp");
        download_and_verify(
            &client,
            app,
            "FFmpeg (LGPL)",
            step,
            total_steps,
            FFMPEG_ZIP_URL,
            expected,
            &ffmpeg_zip_tmp,
        )
        .await?;

        emit_progress(
            app,
            ProgressPayload {
                component: "FFmpeg (LGPL)",
                stage: "extracting",
                downloaded_bytes: 0,
                total_bytes: None,
                step_index: step,
                total_steps,
                message: "Mengekstrak FFmpeg dan pustaka DLL...",
            },
        );
        let bin_dir_clone = paths.bin_dir.clone();
        let ffmpeg_zip_clone = ffmpeg_zip_tmp.clone();
        let (ffmpeg_extracted, dll_names) = tokio::task::spawn_blocking(move || {
            let res = extract_ffmpeg_shared_zip(&ffmpeg_zip_clone, &bin_dir_clone);
            let _ = fs::remove_file(&ffmpeg_zip_clone);
            res
        })
        .await
        .map_err(|e| format!("Task ekstraksi FFmpeg gagal: {e}"))??;
        for (tmp, final_path) in ffmpeg_extracted {
            replace_file_atomic(&tmp, &final_path)?;
        }
        cleanup_stale_dlls(&paths.bin_dir, &dll_names);
        manifest.ffmpeg_sha256 = Some(expected.to_string());
        manifest.ffmpeg_dlls = dll_names;
        save_manifest(&paths.manifest, &manifest)?;
    }

    emit_progress(
        app,
        ProgressPayload {
            component: "Semua Engine",
            stage: "done",
            downloaded_bytes: 100,
            total_bytes: Some(100),
            step_index: total_steps,
            total_steps,
            message: "Komponen engine siap digunakan.",
        },
    );

    get_engine_status(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn parses_ytdlp_and_btbn_shared_checksums() {
        let ytdlp_manifest = "\
54dc23fc00000000000000000000000000000000000000000000000000000000  yt-dlp
4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6  yt-dlp.exe
";
        assert_eq!(
            parse_gnu_sha256(ytdlp_manifest, "yt-dlp.exe").unwrap(),
            "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6"
        );

        let btbn_manifest = "\
99ff6b9db245cc23ffd4ac0b7e67af5468034fe053df1b2d5a8559f8c999ab3f  ffmpeg-master-latest-win64-lgpl-shared.zip
";
        assert_eq!(
            parse_gnu_sha256(btbn_manifest, FFMPEG_ASSET_NAME).unwrap(),
            "99ff6b9db245cc23ffd4ac0b7e67af5468034fe053df1b2d5a8559f8c999ab3f"
        );
        assert!(parse_gnu_sha256(btbn_manifest, "missing.zip").is_err());
    }

    #[test]
    fn parses_deno_powershell_and_gnu_checksums() {
        let deno_ps = "\r\nAlgorithm : SHA256\r\nHash      : EFDEB5D780FABA02B4AF2DDDAAAE6B360C188F97F0E43774DF56E0240B7AEADE\r\nPath      : C:\\a\\deno\\deno\\target\\release\\deno-x86_64-pc-windows-msvc.zip\r\n";
        assert_eq!(
            parse_deno_sha256(deno_ps).unwrap(),
            "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade"
        );

        let deno_gnu = "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade  deno-x86_64-pc-windows-msvc.zip\n";
        assert_eq!(
            parse_deno_sha256(deno_gnu).unwrap(),
            "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade"
        );
        assert!(parse_deno_sha256("invalid content").is_err());
    }

    #[test]
    fn saves_and_loads_manifest_with_fallback() {
        let dir = std::env::temp_dir().join(format!("unduhin_man_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("engine-state.json");

        assert_eq!(load_manifest(&path), EngineManifest::default());

        let manifest = EngineManifest {
            yt_dlp_sha256: Some("aaa".to_string()),
            deno_sha256: None,
            ffmpeg_sha256: Some("bbb".to_string()),
            ffmpeg_dlls: vec!["avcodec-62.dll".to_string()],
        };
        save_manifest(&path, &manifest).unwrap();
        assert_eq!(load_manifest(&path), manifest);

        fs::write(&path, "{bad json").unwrap();
        assert_eq!(load_manifest(&path), EngineManifest::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn computes_only_changed_or_missing_installed_updates() {
        let manifest = EngineManifest {
            yt_dlp_sha256: Some("old_yt".to_string()),
            deno_sha256: Some("same_deno".to_string()),
            ffmpeg_sha256: Some("same_ff".to_string()),
            ffmpeg_dlls: vec!["avcodec-62.dll".to_string()],
        };
        let remote = RemoteHashes {
            yt_dlp: Some("new_yt".to_string()),
            deno: Some("same_deno".to_string()),
            ffmpeg: Some("same_ff".to_string()),
        };

        // Only yt-dlp changed
        let installed_all = InstalledFlags {
            yt_dlp: true,
            deno: true,
            media: true,
        };
        assert_eq!(
            compute_outdated_components(installed_all, &manifest, &remote),
            vec!["yt-dlp".to_string()]
        );

        // Uninstalled yt-dlp/deno must not be flagged when only media is installed
        let media_only = InstalledFlags {
            yt_dlp: false,
            deno: false,
            media: true,
        };
        assert!(compute_outdated_components(media_only, &manifest, &remote).is_empty());

        // Legacy install with no recorded hash is flagged for update
        let legacy = EngineManifest::default();
        assert_eq!(
            compute_outdated_components(media_only, &legacy, &remote),
            vec!["FFmpeg (LGPL)".to_string()]
        );
    }

    #[test]
    fn extracts_shared_dlls_safely_and_cleans_stale_dlls() {
        let dir = std::env::temp_dir().join(format!("unduhin_ffzip_{}", uuid::Uuid::new_v4()));
        let bin_dir = dir.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();

        // Pre-existing stale DLL that should be removed after update
        let stale_dll = bin_dir.join("avcodec-61.dll");
        fs::write(&stale_dll, b"old-dll").unwrap();

        let zip_path = dir.join("shared.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zip = ZipWriter::new(file);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

            for (entry_path, body) in [
                ("ffmpeg-master/bin/ffmpeg.exe", b"ff".as_slice()),
                ("ffmpeg-master/bin/ffprobe.exe", b"fp".as_slice()),
                ("ffmpeg-master/bin/avcodec-62.dll", b"dll1".as_slice()),
                ("ffmpeg-master/bin/avutil-60.dll", b"dll2".as_slice()),
                ("ffmpeg-master/doc/readme.txt", b"ignore".as_slice()),
                ("../evil.dll", b"bad".as_slice()),
            ] {
                zip.start_file(entry_path, opts).unwrap();
                zip.write_all(body).unwrap();
            }
            zip.finish().unwrap();
        }

        let (pairs, dlls) = extract_ffmpeg_shared_zip(&zip_path, &bin_dir).unwrap();
        for (tmp, final_path) in pairs {
            replace_file_atomic(&tmp, &final_path).unwrap();
        }
        cleanup_stale_dlls(&bin_dir, &dlls);

        assert!(bin_dir.join("ffmpeg.exe").is_file());
        assert!(bin_dir.join("ffprobe.exe").is_file());
        assert!(bin_dir.join("avcodec-62.dll").is_file());
        assert!(bin_dir.join("avutil-60.dll").is_file());
        assert!(!stale_dll.exists());
        assert!(!bin_dir.join("readme.txt").exists());
        assert!(!dir.join("evil.dll").exists());
        assert_eq!(
            dlls,
            vec!["avcodec-62.dll".to_string(), "avutil-60.dll".to_string()]
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
