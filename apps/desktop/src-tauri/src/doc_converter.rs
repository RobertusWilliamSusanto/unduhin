use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lopdf::Document;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

use crate::doc_tools::{validate_document_file, DocumentMode};
use crate::downloader::{
    attach_child_to_job, cleanup_staging_with_retry, configure_command, move_to_downloads,
    JobObject,
};
use crate::validator::{resolve_unique_destination_with_allowed, sanitize_filename};

const CONVERT_TIMEOUT_SECS: u64 = 120;
const ALLOWED_CONVERT_EXTS: &[&str] = &["pdf", "docx"];

const WORD_COM_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$inPath = $env:UNDUHIN_INPUT_PATH
$outPath = $env:UNDUHIN_OUTPUT_PATH
$fmt = [int]$env:UNDUHIN_WORD_FORMAT
if ([string]::IsNullOrWhiteSpace($inPath) -or [string]::IsNullOrWhiteSpace($outPath)) {
  throw 'Input atau output path kosong.'
}
$word = $null
$doc = $null
try {
  $word = New-Object -ComObject Word.Application
  $word.Visible = $false
  $word.DisplayAlerts = 0
  $doc = $word.Documents.Open($inPath, $false, $true)
  $doc.SaveAs2([ref]$outPath, [ref]$fmt)
} finally {
  if ($null -ne $doc) {
    try { $doc.Close($false) } catch {}
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($doc)
    $doc = $null
  }
  if ($null -ne $word) {
    try { $word.Quit() } catch {}
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($word)
    $word = $null
  }
  [GC]::Collect()
  [GC]::WaitForPendingFinalizers()
}
"#;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ConvertTargetFormat {
    Pdf,
    Docx,
}

impl ConvertTargetFormat {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
        }
    }

    fn word_save_format(self) -> &'static str {
        match self {
            // wdFormatPDF = 17, wdFormatXMLDocument (.docx) = 16
            Self::Pdf => "17",
            Self::Docx => "16",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BridgeEngine {
    LibreOffice,
    MsWord,
}

impl BridgeEngine {
    fn label(self) -> &'static str {
        match self {
            Self::LibreOffice => "LibreOffice",
            Self::MsWord => "Microsoft Word",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DocBridgeStatus {
    pub libreoffice_available: bool,
    pub ms_word_available: bool,
    pub can_convert: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DocConvertRequest {
    pub input_path: String,
    pub target_format: ConvertTargetFormat,
}

#[derive(Clone, Debug, Serialize)]
pub struct DocConvertResult {
    pub output_path: String,
    pub engine_used: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct DocConvertProgress {
    pub stage: String,
    pub message: String,
}

pub fn find_libreoffice_exe() -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("soffice.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
            #[cfg(not(windows))]
            {
                let unix_candidate = dir.join("soffice");
                if unix_candidate.is_file() {
                    return Some(unix_candidate);
                }
            }
        }
    }

    #[cfg(windows)]
    {
        for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = std::env::var_os(env_key) {
                let candidate = PathBuf::from(base)
                    .join("LibreOffice")
                    .join("program")
                    .join("soffice.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        if let Some(local_app) = std::env::var_os("LOCALAPPDATA") {
            let candidate = PathBuf::from(local_app)
                .join("Programs")
                .join("LibreOffice")
                .join("program")
                .join("soffice.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

#[cfg(windows)]
pub fn is_ms_word_available() -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, KEY_READ,
    };

    let subkey: Vec<u16> = OsStr::new(r"Word.Application\CLSID")
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    let status =
        unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status == ERROR_SUCCESS {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        true
    } else {
        false
    }
}

#[cfg(not(windows))]
pub fn is_ms_word_available() -> bool {
    false
}

pub fn detect_doc_bridge_status() -> DocBridgeStatus {
    let libreoffice_available = find_libreoffice_exe().is_some();
    let ms_word_available = is_ms_word_available();
    DocBridgeStatus {
        libreoffice_available,
        ms_word_available,
        can_convert: libreoffice_available || ms_word_available,
    }
}

pub fn path_to_libreoffice_file_uri(dir: &Path) -> Result<String, String> {
    let raw = dir.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let normalized = stripped.replace('\\', "/");

    let bytes = normalized.as_bytes();
    let is_windows_drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';

    if is_windows_drive {
        let mut encoded = String::with_capacity(normalized.len() + 16);
        for (i, ch) in normalized.char_indices() {
            if i == 0 || i == 1 || ch == '/' || ch.is_ascii_alphanumeric() || "-._~".contains(ch) {
                encoded.push(ch);
            } else {
                for b in ch.to_string().as_bytes() {
                    encoded.push_str(&format!("%{b:02X}"));
                }
            }
        }
        return Ok(format!("file:///{encoded}"));
    }

    Url::from_file_path(Path::new(stripped))
        .map(|u| u.to_string())
        .map_err(|_| "Gagal mengonversi path profil LibreOffice ke URI file:///.".to_string())
}

pub fn sanitize_convert_output_stem(input_path: &Path) -> String {
    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unduhin_dokumen");
    sanitize_filename(stem)
}

pub fn validate_doc_convert_input(
    raw_path: &str,
    target: ConvertTargetFormat,
) -> Result<(PathBuf, ConvertTargetFormat), String> {
    let (path, source_mode, _size) = validate_document_file(raw_path, None)?;
    if source_mode == DocumentMode::Xlsx {
        return Err("Konversi ini hanya mendukung file .pdf dan .docx.".to_string());
    }
    if source_mode.ext() == target.ext() {
        return Err("Format tujuan sama dengan format file asal.".to_string());
    }

    if source_mode == DocumentMode::Pdf {
        match Document::load(&path) {
            Ok(doc) => {
                if doc.is_encrypted() {
                    return Err("PDF dilindungi kata sandi dan tidak dapat dikonversi.".to_string());
                }
            }
            Err(err) => {
                let lower = err.to_string().to_ascii_lowercase();
                if lower.contains("encrypt")
                    || lower.contains("password")
                    || lower.contains("decrypt")
                {
                    return Err("PDF dilindungi kata sandi dan tidak dapat dikonversi.".to_string());
                }
                return Err(format!("File PDF tidak dapat dibaca: {err}"));
            }
        }
    }

    Ok((path, target))
}

fn emit_convert_progress(app: &AppHandle, stage: &str, message: &str) {
    let _ = app.emit(
        "doc-convert-progress",
        DocConvertProgress {
            stage: stage.to_string(),
            message: message.to_string(),
        },
    );
}

fn engine_priority(
    target: ConvertTargetFormat,
    libreoffice: Option<&Path>,
    ms_word: bool,
) -> Vec<BridgeEngine> {
    let order = match target {
        ConvertTargetFormat::Pdf => [BridgeEngine::LibreOffice, BridgeEngine::MsWord],
        ConvertTargetFormat::Docx => [BridgeEngine::MsWord, BridgeEngine::LibreOffice],
    };

    order
        .into_iter()
        .filter(|e| match e {
            BridgeEngine::LibreOffice => libreoffice.is_some(),
            BridgeEngine::MsWord => ms_word,
        })
        .collect()
}

async fn find_converted_file(dir: &Path, expected_ext: &str) -> Result<PathBuf, String> {
    let mut entries = tokio::fs::read_dir(dir)
        .await
        .map_err(|e| format!("Gagal membaca hasil konversi di staging: {e}"))?;
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|e| format!("Gagal memindai hasil konversi: {e}"))?
    {
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(expected_ext))
        {
            return Ok(p);
        }
    }
    Err(format!(
        "File hasil .{expected_ext} tidak dihasilkan oleh engine."
    ))
}

async fn convert_with_libreoffice(
    soffice_exe: &Path,
    input_path: &Path,
    target: ConvertTargetFormat,
    attempt_dir: &Path,
    job: &Arc<JobObject>,
) -> Result<PathBuf, String> {
    let profile_dir = attempt_dir.join("lo-profile");
    let out_dir = attempt_dir.join("out");
    tokio::fs::create_dir_all(&profile_dir)
        .await
        .map_err(|e| format!("Gagal membuat profil sementara LibreOffice: {e}"))?;
    tokio::fs::create_dir_all(&out_dir)
        .await
        .map_err(|e| format!("Gagal membuat folder output staging: {e}"))?;

    let profile_uri = path_to_libreoffice_file_uri(&profile_dir)?;
    let mut args = vec![
        format!("-env:UserInstallation={profile_uri}"),
        "--headless".to_string(),
        "--nologo".to_string(),
        "--nodefault".to_string(),
        "--nofirststartwizard".to_string(),
        "--norestore".to_string(),
    ];
    if target == ConvertTargetFormat::Docx {
        args.push("--infilter=writer_pdf_import".to_string());
    }
    args.extend([
        "--convert-to".to_string(),
        target.ext().to_string(),
        "--outdir".to_string(),
        out_dir.to_string_lossy().into_owned(),
        input_path.to_string_lossy().into_owned(),
    ]);

    let mut cmd = configure_command(soffice_exe, &args);
    let child = cmd
        .spawn()
        .map_err(|e| format!("Gagal menjalankan LibreOffice: {e}"))?;
    attach_child_to_job(&child, job)?;

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Gagal menunggu proses LibreOffice: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr
            .lines()
            .next()
            .unwrap_or("Konversi LibreOffice gagal.");
        return Err(format!("LibreOffice gagal: {detail}"));
    }

    find_converted_file(&out_dir, target.ext()).await
}

async fn convert_with_ms_word(
    input_path: &Path,
    target: ConvertTargetFormat,
    attempt_dir: &Path,
    job: &Arc<JobObject>,
) -> Result<PathBuf, String> {
    tokio::fs::create_dir_all(attempt_dir)
        .await
        .map_err(|e| format!("Gagal membuat folder staging Word: {e}"))?;
    let staged_out = attempt_dir.join(format!("output.{}", target.ext()));

    let args = vec![
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-ExecutionPolicy".to_string(),
        "Bypass".to_string(),
        "-Command".to_string(),
        WORD_COM_SCRIPT.to_string(),
    ];

    let mut cmd = configure_command(Path::new("powershell.exe"), &args);
    cmd.env("UNDUHIN_INPUT_PATH", input_path)
        .env("UNDUHIN_OUTPUT_PATH", &staged_out)
        .env("UNDUHIN_WORD_FORMAT", target.word_save_format());

    let child = cmd
        .spawn()
        .map_err(|e| format!("Gagal menjalankan bridge Microsoft Word: {e}"))?;
    attach_child_to_job(&child, job)?;

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Gagal menunggu proses Microsoft Word: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("Konversi Microsoft Word gagal.");
        return Err(format!("Microsoft Word gagal: {detail}"));
    }
    if !staged_out.is_file() {
        return Err(format!(
            "Microsoft Word tidak menghasilkan file .{}.",
            target.ext()
        ));
    }

    Ok(staged_out)
}

pub async fn run_convert_document(
    app: &AppHandle,
    request: DocConvertRequest,
) -> Result<DocConvertResult, String> {
    let (input_path, target) =
        validate_doc_convert_input(&request.input_path, request.target_format)?;
    let libreoffice = find_libreoffice_exe();
    let ms_word = is_ms_word_available();
    let engines = engine_priority(target, libreoffice.as_deref(), ms_word);
    if engines.is_empty() {
        return Err(
            "Konversi PDF ↔ DOCX membutuhkan Microsoft Word atau LibreOffice terpasang di Windows."
                .to_string(),
        );
    }

    let downloads_dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("Gagal mengakses folder Downloads: {e}"))?;
    tokio::fs::create_dir_all(&downloads_dir)
        .await
        .map_err(|e| format!("Gagal menyiapkan folder Downloads: {e}"))?;

    let base_data = app
        .path()
        .app_local_data_dir()
        .map_err(|e| format!("Gagal mengakses folder data lokal: {e}"))?;
    let staging_dir = base_data
        .join("staging")
        .join(uuid::Uuid::new_v4().to_string());
    tokio::fs::create_dir_all(&staging_dir)
        .await
        .map_err(|e| format!("Gagal membuat folder staging: {e}"))?;

    let mut last_err = String::new();
    let mut succeeded: Option<(PathBuf, BridgeEngine)> = None;

    for (idx, engine) in engines.iter().copied().enumerate() {
        let attempt_dir = staging_dir.join(format!("attempt-{idx}"));
        let job = match JobObject::new() {
            Ok(j) => Arc::new(j),
            Err(e) => {
                last_err = e;
                break;
            }
        };

        emit_convert_progress(
            app,
            "converting",
            &format!("Mengonversi dokumen dengan {}...", engine.label()),
        );

        let fut = async {
            match engine {
                BridgeEngine::LibreOffice => {
                    let exe = libreoffice
                        .as_deref()
                        .ok_or_else(|| "LibreOffice tidak ditemukan.".to_string())?;
                    convert_with_libreoffice(exe, &input_path, target, &attempt_dir, &job).await
                }
                BridgeEngine::MsWord => {
                    convert_with_ms_word(&input_path, target, &attempt_dir, &job).await
                }
            }
        };

        let timed = tokio::time::timeout(Duration::from_secs(CONVERT_TIMEOUT_SECS), fut).await;
        job.terminate();

        match timed {
            Ok(Ok(out_path)) => {
                succeeded = Some((out_path, engine));
                break;
            }
            Ok(Err(err)) => {
                last_err = err;
            }
            Err(_) => {
                last_err = format!(
                    "Konversi dengan {} melebihi batas waktu {CONVERT_TIMEOUT_SECS} detik.",
                    engine.label()
                );
            }
        }
    }

    let final_result = match succeeded {
        Some((staged_file, used_engine)) => {
            emit_convert_progress(app, "finalizing", "Menyimpan hasil ke folder Downloads...");
            let save_res = (|| -> Result<(PathBuf, BridgeEngine), String> {
                let canon_downloads = downloads_dir
                    .canonicalize()
                    .map_err(|e| format!("Folder Downloads tidak valid: {e}"))?;
                let stem = sanitize_convert_output_stem(&input_path);
                let dest = resolve_unique_destination_with_allowed(
                    &canon_downloads,
                    &stem,
                    target.ext(),
                    ALLOWED_CONVERT_EXTS,
                )?;
                if dest.parent() != Some(canon_downloads.as_path()) {
                    return Err("Path output keluar dari folder Downloads.".to_string());
                }
                Ok((dest, used_engine))
            })();

            match save_res {
                Ok((dest, engine)) => match move_to_downloads(&staged_file, &dest).await {
                    Ok(()) => {
                        let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
                        emit_convert_progress(app, "done", "Konversi selesai.");
                        Ok(DocConvertResult {
                            output_path: dest.to_string_lossy().into_owned(),
                            engine_used: engine.label().to_string(),
                            size_bytes,
                        })
                    }
                    Err(e) => Err(e),
                },
                Err(e) => Err(e),
            }
        }
        None => Err(last_err),
    };

    cleanup_staging_with_retry(&staging_dir).await;

    if let Err(ref msg) = final_result {
        emit_convert_progress(app, "error", msg);
    }

    final_result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn temp_dir(prefix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{prefix}_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_minimal_docx(path: &Path) {
        let file = File::create(path).unwrap();
        let mut z = ZipWriter::new(file);
        z.start_file("word/document.xml", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"<w:document><w:body><w:p/></w:body></w:document>")
            .unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn rejects_fake_magic_bytes_and_same_format_targets() {
        let dir = temp_dir("unduhin_bridge_val");

        let fake_pdf = dir.join("fake.pdf");
        fs::write(&fake_pdf, b"hello world").unwrap();
        assert!(
            validate_doc_convert_input(fake_pdf.to_str().unwrap(), ConvertTargetFormat::Docx)
                .is_err()
        );

        let fake_docx = dir.join("fake.docx");
        fs::write(&fake_docx, b"not a zip").unwrap();
        assert!(
            validate_doc_convert_input(fake_docx.to_str().unwrap(), ConvertTargetFormat::Pdf)
                .is_err()
        );

        let valid_pdf = dir.join("real.pdf");
        fs::write(&valid_pdf, b"%PDF-1.4\n%%EOF").unwrap();
        assert!(
            validate_doc_convert_input(valid_pdf.to_str().unwrap(), ConvertTargetFormat::Pdf)
                .is_err()
        );

        let valid_docx = dir.join("real.docx");
        write_minimal_docx(&valid_docx);
        assert!(validate_doc_convert_input(
            valid_docx.to_str().unwrap(),
            ConvertTargetFormat::Docx
        )
        .is_err());
        assert!(
            validate_doc_convert_input(valid_docx.to_str().unwrap(), ConvertTargetFormat::Pdf)
                .is_ok()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitizes_output_stem_for_windows() {
        assert_eq!(
            sanitize_convert_output_stem(Path::new("CON.pdf")),
            "media_CON"
        );
        assert_eq!(
            sanitize_convert_output_stem(Path::new("Laporan: Final?.docx")),
            "Laporan Final"
        );
    }

    #[test]
    fn formats_libreoffice_windows_profile_uri() {
        let uri =
            path_to_libreoffice_file_uri(Path::new(r"\\?\C:\Users\Robertus William\staging\lo"))
                .unwrap();
        assert_eq!(uri, "file:///C:/Users/Robertus%20William/staging/lo");
        assert!(!uri.contains('\\'));
    }

    #[test]
    fn applies_expected_engine_priority() {
        let lo = Path::new("soffice.exe");
        assert_eq!(
            engine_priority(ConvertTargetFormat::Pdf, Some(lo), true),
            vec![BridgeEngine::LibreOffice, BridgeEngine::MsWord]
        );
        assert_eq!(
            engine_priority(ConvertTargetFormat::Docx, Some(lo), true),
            vec![BridgeEngine::MsWord, BridgeEngine::LibreOffice]
        );
        assert!(engine_priority(ConvertTargetFormat::Pdf, None, false).is_empty());
    }
}
