use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

pub const YTDLP_BIN_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
pub const YTDLP_SUM_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";

pub const FFMPEG_ZIP_URL: &str =
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-lgpl.zip";
pub const FFMPEG_SUM_URL: &str =
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/checksums.sha256";
const FFMPEG_ASSET_NAME: &str = "ffmpeg-master-latest-win64-lgpl.zip";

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
}

#[derive(Clone, Debug, Serialize)]
pub struct EngineStatus {
    pub ready: bool,
    pub yt_dlp: bool,
    pub ffmpeg: bool,
    pub ffprobe: bool,
    pub deno: bool,
    pub bin_dir: String,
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
        bin_dir,
    })
}

pub fn get_engine_status(app: &AppHandle) -> Result<EngineStatus, String> {
    let paths = resolve_engine_paths(app)?;
    let yt_dlp = paths.yt_dlp.is_file();
    let ffmpeg = paths.ffmpeg.is_file();
    let ffprobe = paths.ffprobe.is_file();
    let deno = paths.deno.is_file();
    Ok(EngineStatus {
        ready: yt_dlp && ffmpeg && ffprobe && deno,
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
    // Deno publishes Windows checksums via PowerShell Get-FileHash:
    // Algorithm : SHA256
    // Hash      : <64-HEX>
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

    // Fallback in case upstream switches to GNU sha256sum format
    if let Some(first_token) = content.split_whitespace().next() {
        if is_hex_sha256(first_token) {
            return Ok(first_token.to_ascii_lowercase());
        }
    }

    Err("Gagal mem-parsing checksum SHA-256 resmi Deno.".to_string())
}

fn emit_progress(
    app: &AppHandle,
    component: &str,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    step_index: u8,
    message: &str,
) {
    let _ = app.emit(
        "engine-setup-progress",
        EngineSetupProgress {
            component: component.to_string(),
            stage: stage.to_string(),
            downloaded_bytes,
            total_bytes,
            step_index,
            total_steps: 3,
            message: message.to_string(),
        },
    );
}

async fn download_and_verify(
    client: &Client,
    app: &AppHandle,
    component: &str,
    step_index: u8,
    url: &str,
    expected_sha256: &str,
    dest_tmp: &Path,
) -> Result<(), String> {
    emit_progress(
        app,
        component,
        "downloading",
        0,
        None,
        step_index,
        &format!("Mengunduh {component}..."),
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
                component,
                "downloading",
                downloaded,
                total_bytes,
                step_index,
                &format!("Mengunduh {component}..."),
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
        component,
        "verifying",
        downloaded,
        total_bytes,
        step_index,
        &format!("Memverifikasi SHA-256 {component}..."),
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
        // Zip-slip guard via enclosed_name()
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

pub async fn update_all_engines(
    app: &AppHandle,
    state: &EngineUpdateState,
) -> Result<EngineStatus, String> {
    if state
        .updating
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Pembaruan engine sedang berjalan.".to_string());
    }

    let result = update_all_engines_inner(app).await;
    state.updating.store(false, Ordering::SeqCst);
    result
}

async fn update_all_engines_inner(app: &AppHandle) -> Result<EngineStatus, String> {
    let paths = resolve_engine_paths(app)?;
    tokio::fs::create_dir_all(&paths.bin_dir)
        .await
        .map_err(|e| format!("Gagal membuat folder bin: {e}"))?;

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .user_agent("unduhin/0.1.0")
        .build()
        .map_err(|e| format!("Gagal inisialisasi HTTP client: {e}"))?;

    // Step 1: yt-dlp.exe
    emit_progress(
        app,
        "yt-dlp",
        "verifying",
        0,
        None,
        1,
        "Mengambil checksum resmi yt-dlp...",
    );
    let ytdlp_sums = client
        .get(YTDLP_SUM_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Gagal mengambil SHA2-256SUMS yt-dlp: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Gagal membaca SHA2-256SUMS yt-dlp: {e}"))?;
    let ytdlp_expected = parse_gnu_sha256(&ytdlp_sums, "yt-dlp.exe")?;

    let ytdlp_tmp = paths.bin_dir.join("yt-dlp.exe.tmp");
    download_and_verify(
        &client,
        app,
        "yt-dlp",
        1,
        YTDLP_BIN_URL,
        &ytdlp_expected,
        &ytdlp_tmp,
    )
    .await?;
    replace_file_atomic(&ytdlp_tmp, &paths.yt_dlp)?;

    // Step 2: Deno runtime
    emit_progress(
        app,
        "Deno",
        "verifying",
        0,
        None,
        2,
        "Mengambil checksum resmi Deno...",
    );
    let deno_sum_text = client
        .get(DENO_SUM_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Gagal mengambil checksum Deno: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Gagal membaca checksum Deno: {e}"))?;
    let deno_expected = parse_deno_sha256(&deno_sum_text)?;

    let deno_zip_tmp = paths.bin_dir.join("deno.zip.tmp");
    download_and_verify(
        &client,
        app,
        "Deno",
        2,
        DENO_ZIP_URL,
        &deno_expected,
        &deno_zip_tmp,
    )
    .await?;

    emit_progress(
        app,
        "Deno",
        "extracting",
        0,
        None,
        2,
        "Mengekstrak deno.exe...",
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

    // Step 3: FFmpeg + FFprobe (LGPL build)
    emit_progress(
        app,
        "FFmpeg (LGPL)",
        "verifying",
        0,
        None,
        3,
        "Mengambil checksum resmi FFmpeg LGPL...",
    );
    let ffmpeg_sums = client
        .get(FFMPEG_SUM_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Gagal mengambil checksums.sha256 FFmpeg: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Gagal membaca checksums.sha256 FFmpeg: {e}"))?;
    let ffmpeg_expected = parse_gnu_sha256(&ffmpeg_sums, FFMPEG_ASSET_NAME)?;

    let ffmpeg_zip_tmp = paths.bin_dir.join("ffmpeg-lgpl.zip.tmp");
    download_and_verify(
        &client,
        app,
        "FFmpeg (LGPL)",
        3,
        FFMPEG_ZIP_URL,
        &ffmpeg_expected,
        &ffmpeg_zip_tmp,
    )
    .await?;

    emit_progress(
        app,
        "FFmpeg (LGPL)",
        "extracting",
        0,
        None,
        3,
        "Mengekstrak ffmpeg.exe dan ffprobe.exe...",
    );
    let bin_dir_clone = paths.bin_dir.clone();
    let ffmpeg_zip_clone = ffmpeg_zip_tmp.clone();
    let ffmpeg_extracted = tokio::task::spawn_blocking(move || {
        let res = extract_zip_binaries(
            &ffmpeg_zip_clone,
            &bin_dir_clone,
            &["ffmpeg.exe", "ffprobe.exe"],
        );
        let _ = fs::remove_file(&ffmpeg_zip_clone);
        res
    })
    .await
    .map_err(|e| format!("Task ekstraksi FFmpeg gagal: {e}"))??;
    for (tmp, final_path) in ffmpeg_extracted {
        replace_file_atomic(&tmp, &final_path)?;
    }

    emit_progress(
        app,
        "Semua Engine",
        "done",
        100,
        Some(100),
        3,
        "Semua komponen engine siap digunakan.",
    );

    get_engine_status(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ytdlp_and_btbn_gnu_checksums() {
        let ytdlp_manifest = "\
54dc23fc00000000000000000000000000000000000000000000000000000000  yt-dlp
4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6  yt-dlp.exe
";
        assert_eq!(
            parse_gnu_sha256(ytdlp_manifest, "yt-dlp.exe").unwrap(),
            "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6"
        );

        let btbn_manifest = "\
aee213fd787b780b96eeb52695e9d92ac57058978131e0bcb555a50504ae6f9e  ffmpeg-master-latest-win64-lgpl.zip
";
        assert_eq!(
            parse_gnu_sha256(btbn_manifest, FFMPEG_ASSET_NAME).unwrap(),
            "aee213fd787b780b96eeb52695e9d92ac57058978131e0bcb555a50504ae6f9e"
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
}
