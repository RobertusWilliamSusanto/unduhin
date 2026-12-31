use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use calamine::{open_workbook, Data, Reader as CalamineReader, Xlsx};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use quick_xml::events::{BytesEnd, Event};
use quick_xml::{Reader as XmlReader, Writer as XmlWriter};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::downloader::cleanup_staging_with_retry;
use crate::validator::{resolve_unique_destination_with_allowed, sanitize_filename};

pub const MAX_DOC_FILE_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_DOC_BATCH_FILES: usize = 50;
pub const MAX_PDF_OUTPUT_PAGES: u32 = 1_000;
pub const MAX_XLSX_OUTPUT_SHEETS: u32 = 200;

const MAX_ZIP_ENTRIES: usize = 4_096;
const MAX_ZIP_TOTAL_UNCOMPRESSED_BYTES: u64 = 250 * 1024 * 1024;
const MAX_ZIP_RATIO_CHECK_THRESHOLD: u64 = 1024 * 1024;
const MAX_ZIP_COMPRESSION_RATIO: u64 = 100;
const MAX_SINGLE_XML_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EXPANDED_RANGE_ITEMS: usize = 10_000;
const ALLOWED_DOC_OUTPUT_EXTS: &[&str] = &["pdf", "docx", "xlsx"];
const DOCX_PAGE_BREAK_XML: &[u8] = br#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#;
const EXCEL_SHEET_MAX_CHARS: usize = 31;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DocumentMode {
    Pdf,
    Docx,
    Xlsx,
}

impl DocumentMode {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DocumentInspectItem {
    pub path: String,
    pub file_name: String,
    pub file_type: DocumentMode,
    pub size_bytes: u64,
    pub page_count: Option<u32>,
    pub sheet_names: Option<Vec<String>>,
    pub is_encrypted: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MergeSplitItem {
    pub path: String,
    pub page_range: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MergeSplitRequest {
    pub mode: DocumentMode,
    pub items: Vec<MergeSplitItem>,
    pub output_name: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct MergeSplitResult {
    pub output_path: String,
    pub output_format: DocumentMode,
    pub total_pages: u32,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct DocMergeProgress {
    pub stage: String,
    pub current: usize,
    pub total: usize,
    pub message: String,
}

pub fn parse_page_ranges(input: &str, max_pages: u32) -> Result<Vec<u32>, String> {
    if max_pages == 0 {
        return Err("Dokumen tidak memiliki halaman atau sheet untuk diproses.".to_string());
    }

    let trimmed = input.trim();
    if trimmed.is_empty() {
        if max_pages as usize > MAX_EXPANDED_RANGE_ITEMS {
            return Err(format!(
                "Jumlah halaman/sheet ({max_pages}) melebihi batas aman {MAX_EXPANDED_RANGE_ITEMS}."
            ));
        }
        return Ok((1..=max_pages).collect());
    }

    let mut result = Vec::new();
    for raw_part in trimmed.split(',') {
        let part = raw_part.trim();
        if part.is_empty() {
            return Err(
                "Format rentang tidak valid: terdapat pemisah koma kosong (contoh: 1-3, 5)."
                    .to_string(),
            );
        }

        if let Some((start_raw, end_raw)) = part.split_once('-') {
            if end_raw.contains('-') {
                return Err(format!("Format rentang tidak valid: '{part}'."));
            }
            let start = parse_positive_page_num(start_raw.trim(), max_pages)?;
            let end = parse_positive_page_num(end_raw.trim(), max_pages)?;
            if start > end {
                return Err(format!(
                    "Rentang terbalik '{start}-{end}': angka awal harus lebih kecil atau sama dengan angka akhir."
                ));
            }
            let count = (end - start + 1) as usize;
            if result.len().saturating_add(count) > MAX_EXPANDED_RANGE_ITEMS {
                return Err(format!(
                    "Jumlah halaman/sheet yang dipilih melebihi batas aman {MAX_EXPANDED_RANGE_ITEMS}."
                ));
            }
            result.extend(start..=end);
        } else {
            let page = parse_positive_page_num(part, max_pages)?;
            if result.len() >= MAX_EXPANDED_RANGE_ITEMS {
                return Err(format!(
                    "Jumlah halaman/sheet yang dipilih melebihi batas aman {MAX_EXPANDED_RANGE_ITEMS}."
                ));
            }
            result.push(page);
        }
    }

    Ok(result)
}

fn parse_positive_page_num(token: &str, max_pages: u32) -> Result<u32, String> {
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!(
            "Nilai '{token}' tidak valid. Gunakan angka positif seperti 1, 3, 5-8."
        ));
    }
    let num = token
        .parse::<u32>()
        .map_err(|_| format!("Nomor '{token}' terlalu besar atau tidak valid."))?;
    if num == 0 {
        return Err("Nomor halaman/sheet harus dimulai dari 1 (0 tidak diizinkan).".to_string());
    }
    if num > max_pages {
        return Err(format!(
            "Nomor {num} melebihi jumlah yang tersedia ({max_pages})."
        ));
    }
    Ok(num)
}

pub fn deduplicate_sheet_name(raw_name: &str, used_lower: &mut HashSet<String>) -> String {
    let cleaned: String = raw_name
        .chars()
        .map(|ch| match ch {
            '\\' | '/' | '?' | '*' | '[' | ']' | ':' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('\'').trim();
    let base: String = if trimmed.is_empty() {
        "Sheet".to_string()
    } else {
        trimmed.chars().take(EXCEL_SHEET_MAX_CHARS).collect()
    };

    let candidate_lower = base.to_lowercase();
    if used_lower.insert(candidate_lower) {
        return base;
    }

    for n in 2..=9_999u32 {
        let suffix = format!(" ({n})");
        let max_base_chars = EXCEL_SHEET_MAX_CHARS.saturating_sub(suffix.chars().count());
        let mut prefix: String = base.chars().take(max_base_chars).collect();
        while prefix.ends_with('\'') || prefix.ends_with(' ') {
            prefix.pop();
        }
        if prefix.is_empty() {
            prefix = "S".to_string();
        }
        let candidate = format!("{prefix}{suffix}");
        if used_lower.insert(candidate.to_lowercase()) {
            return candidate;
        }
    }

    let fallback = format!("Sheet_{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
    used_lower.insert(fallback.to_lowercase());
    fallback
}

fn validate_zip_structure(path: &Path, required_entry: &str, label: &str) -> Result<(), String> {
    let file = File::open(path)
        .map_err(|e| format!("Gagal membuka file {label} '{}': {e}", path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|_| format!("File {label} tidak valid atau arsip ZIP rusak."))?;

    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(format!(
            "Arsip {label} memiliki terlalu banyak entri ({}, maks {MAX_ZIP_ENTRIES}).",
            archive.len()
        ));
    }

    let mut total_uncompressed: u64 = 0;
    let mut found_required = false;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|_| format!("Entri internal {label} rusak atau tidak dapat dibaca."))?;
        let name = entry.name();
        if name == required_entry {
            found_required = true;
        }

        let uncompressed = entry.size();
        let compressed = entry.compressed_size();
        total_uncompressed = total_uncompressed.saturating_add(uncompressed);

        if total_uncompressed > MAX_ZIP_TOTAL_UNCOMPRESSED_BYTES {
            return Err(format!(
                "Ukuran hasil dekompresi {label} melebihi batas aman 250 MB."
            ));
        }
        if uncompressed > MAX_ZIP_RATIO_CHECK_THRESHOLD {
            let max_allowed = compressed.max(1).saturating_mul(MAX_ZIP_COMPRESSION_RATIO);
            if uncompressed > max_allowed {
                return Err(format!(
                    "Rasio kompresi file {label} mencurigakan (potensi zip bomb) dan ditolak."
                ));
            }
        }
    }

    if !found_required {
        return Err(format!(
            "Struktur {label} tidak valid (berkas '{required_entry}' tidak ditemukan)."
        ));
    }

    Ok(())
}

pub fn validate_document_file(
    raw_path: &str,
    expected_mode: Option<DocumentMode>,
) -> Result<(PathBuf, DocumentMode, u64), String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Path dokumen tidak boleh kosong.".to_string());
    }

    let path = PathBuf::from(trimmed);
    let meta = fs::metadata(&path)
        .map_err(|_| format!("File dokumen tidak ditemukan: {}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("Path bukan file reguler: {}", path.display()));
    }
    let size = meta.len();
    if size == 0 {
        return Err(format!("File dokumen kosong: {}", path.display()));
    }
    if size > MAX_DOC_FILE_BYTES {
        return Err(format!(
            "Ukuran file '{}' melebihi batas aman 50 MB.",
            path.display()
        ));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    let mode = match ext.as_str() {
        "pdf" => DocumentMode::Pdf,
        "docx" => DocumentMode::Docx,
        "xlsx" => DocumentMode::Xlsx,
        _ => {
            return Err(format!(
                "Format '.{ext}' tidak didukung. Gunakan .pdf, .docx, atau .xlsx."
            ));
        }
    };

    if let Some(expected) = expected_mode {
        if mode != expected {
            return Err(format!(
                "Format file '.{}' tidak cocok dengan mode aktif '.{}'.",
                mode.ext(),
                expected.ext()
            ));
        }
    }

    let mut header = [0u8; 5];
    let mut f =
        File::open(&path).map_err(|e| format!("Gagal membuka file '{}': {e}", path.display()))?;
    let n = f
        .read(&mut header)
        .map_err(|e| format!("Gagal membaca header file '{}': {e}", path.display()))?;

    match mode {
        DocumentMode::Pdf => {
            if n < 5 || &header != b"%PDF-" {
                return Err("File bukan dokumen PDF yang valid (magic bytes salah).".to_string());
            }
        }
        DocumentMode::Docx => {
            if n < 4 || &header[..4] != b"PK\x03\x04" {
                return Err("File bukan dokumen Word (.docx) yang valid.".to_string());
            }
            validate_zip_structure(&path, "word/document.xml", "DOCX")?;
        }
        DocumentMode::Xlsx => {
            if n < 4 || &header[..4] != b"PK\x03\x04" {
                return Err("File bukan workbook Excel (.xlsx) yang valid.".to_string());
            }
            validate_zip_structure(&path, "xl/workbook.xml", "XLSX")?;
        }
    }

    Ok((path, mode, size))
}

fn resolve_file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("dokumen")
        .to_string()
}

fn default_output_stem(items: &[MergeSplitItem], mode: DocumentMode) -> String {
    let first_stem = items
        .first()
        .and_then(|item| Path::new(item.path.trim()).file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("unduhin_dokumen");
    if items.len() == 1 && mode == DocumentMode::Pdf {
        format!("{first_stem}_potongan")
    } else if items.len() == 1 {
        format!("{first_stem}_salinan")
    } else {
        format!("{first_stem}_gabungan")
    }
}

fn resolve_output_stem(
    output_name: Option<&str>,
    items: &[MergeSplitItem],
    mode: DocumentMode,
) -> String {
    let raw = output_name.map(str::trim).unwrap_or("");
    let base = if raw.is_empty() {
        default_output_stem(items, mode)
    } else {
        let lower = raw.to_ascii_lowercase();
        let suffix = format!(".{}", mode.ext());
        if lower.ends_with(&suffix) {
            raw[..raw.len() - suffix.len()].to_string()
        } else {
            raw.to_string()
        }
    };
    sanitize_filename(&base)
}

fn write_staged_to_downloads(
    downloads_dir: &Path,
    staged_file: &Path,
    stem: &str,
    ext: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(downloads_dir)
        .map_err(|e| format!("Gagal menyiapkan folder Downloads: {e}"))?;
    let canon_downloads = downloads_dir
        .canonicalize()
        .map_err(|e| format!("Folder Downloads tidak valid: {e}"))?;
    let dest = resolve_unique_destination_with_allowed(
        &canon_downloads,
        stem,
        ext,
        ALLOWED_DOC_OUTPUT_EXTS,
    )?;
    if dest.parent() != Some(canon_downloads.as_path()) {
        return Err("Path output keluar dari folder Downloads.".to_string());
    }

    if fs::rename(staged_file, &dest).is_err() {
        fs::copy(staged_file, &dest)
            .map_err(|e| format!("Gagal menyalin file hasil ke Downloads: {e}"))?;
        let _ = fs::remove_file(staged_file);
    }
    Ok(dest)
}

fn is_pdf_encryption_error(err_msg: &str) -> bool {
    let lower = err_msg.to_ascii_lowercase();
    lower.contains("encrypt") || lower.contains("password") || lower.contains("decrypt")
}

fn inspect_single_document(
    raw_path: &str,
    expected_mode: Option<DocumentMode>,
) -> Result<DocumentInspectItem, String> {
    let (path, mode, size_bytes) = validate_document_file(raw_path, expected_mode)?;
    let file_name = resolve_file_name(&path);

    match mode {
        DocumentMode::Pdf => match Document::load(&path) {
            Ok(doc) => {
                if doc.is_encrypted() {
                    return Ok(DocumentInspectItem {
                        path: path.to_string_lossy().into_owned(),
                        file_name,
                        file_type: mode,
                        size_bytes,
                        page_count: None,
                        sheet_names: None,
                        is_encrypted: true,
                    });
                }
                let page_count = doc.get_pages().len() as u32;
                Ok(DocumentInspectItem {
                    path: path.to_string_lossy().into_owned(),
                    file_name,
                    file_type: mode,
                    size_bytes,
                    page_count: Some(page_count),
                    sheet_names: None,
                    is_encrypted: false,
                })
            }
            Err(err) => {
                let msg = err.to_string();
                if is_pdf_encryption_error(&msg) {
                    Ok(DocumentInspectItem {
                        path: path.to_string_lossy().into_owned(),
                        file_name,
                        file_type: mode,
                        size_bytes,
                        page_count: None,
                        sheet_names: None,
                        is_encrypted: true,
                    })
                } else {
                    Err(format!("Gagal membaca struktur PDF '{file_name}': {msg}"))
                }
            }
        },
        DocumentMode::Docx => Ok(DocumentInspectItem {
            path: path.to_string_lossy().into_owned(),
            file_name,
            file_type: mode,
            size_bytes,
            page_count: None,
            sheet_names: None,
            is_encrypted: false,
        }),
        DocumentMode::Xlsx => {
            let wb: Xlsx<_> = open_workbook(&path)
                .map_err(|e| format!("Gagal membaca workbook Excel '{file_name}': {e}"))?;
            let sheets = wb.sheet_names();
            Ok(DocumentInspectItem {
                path: path.to_string_lossy().into_owned(),
                file_name,
                file_type: mode,
                size_bytes,
                page_count: Some(sheets.len() as u32),
                sheet_names: Some(sheets),
                is_encrypted: false,
            })
        }
    }
}

fn collect_inherited_page_attr(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut current_id = Some(page_id);
    let mut visited = HashSet::new();

    while let Some(id) = current_id {
        if !visited.insert(id) {
            break;
        }
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(val) = dict.get(key) {
            return Some(val.clone());
        }
        current_id = dict.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    None
}

fn copy_pdf_object(
    src_doc: &Document,
    dst_doc: &mut Document,
    id_map: &mut HashMap<ObjectId, ObjectId>,
    src_id: ObjectId,
) -> ObjectId {
    if let Some(&mapped) = id_map.get(&src_id) {
        return mapped;
    }

    let new_id = dst_doc.new_object_id();
    id_map.insert(src_id, new_id);

    let cloned = match src_doc.get_object(src_id) {
        Ok(obj) => remap_pdf_object(src_doc, dst_doc, id_map, obj.clone()),
        Err(_) => Object::Null,
    };
    dst_doc.set_object(new_id, cloned);
    new_id
}

fn remap_pdf_object(
    src_doc: &Document,
    dst_doc: &mut Document,
    id_map: &mut HashMap<ObjectId, ObjectId>,
    obj: Object,
) -> Object {
    match obj {
        Object::Reference(src_ref) => {
            let new_ref = copy_pdf_object(src_doc, dst_doc, id_map, src_ref);
            Object::Reference(new_ref)
        }
        Object::Array(items) => Object::Array(
            items
                .into_iter()
                .map(|item| remap_pdf_object(src_doc, dst_doc, id_map, item))
                .collect(),
        ),
        Object::Dictionary(dict) => {
            let mut new_dict = Dictionary::new();
            for (k, v) in dict.iter() {
                let mapped_v = remap_pdf_object(src_doc, dst_doc, id_map, v.clone());
                new_dict.set(k.clone(), mapped_v);
            }
            Object::Dictionary(new_dict)
        }
        Object::Stream(stream) => {
            let mut new_dict = Dictionary::new();
            for (k, v) in stream.dict.iter() {
                let mapped_v = remap_pdf_object(src_doc, dst_doc, id_map, v.clone());
                new_dict.set(k.clone(), mapped_v);
            }
            Object::Stream(Stream::new(new_dict, stream.content))
        }
        other => other,
    }
}

pub fn merge_split_pdfs_to_path<F>(
    items: &[(PathBuf, Option<String>)],
    output_path: &Path,
    mut on_progress: F,
) -> Result<u32, String>
where
    F: FnMut(usize, usize, String),
{
    if items.is_empty() {
        return Err("Pilih minimal 1 file PDF.".to_string());
    }
    if items.len() > MAX_DOC_BATCH_FILES {
        return Err(format!(
            "Maksimal {MAX_DOC_BATCH_FILES} file per proses penggabungan."
        ));
    }

    let mut merged = Document::with_version("1.5");
    let pages_id = merged.new_object_id();
    let catalog_id = merged.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    let mut total_pages: u32 = 0;

    for (idx, (path, range_opt)) in items.iter().enumerate() {
        let name = resolve_file_name(path);
        on_progress(idx + 1, items.len(), format!("Memproses PDF: {name}..."));

        let src_doc = Document::load(path).map_err(|err| {
            let msg = err.to_string();
            if is_pdf_encryption_error(&msg) {
                format!("PDF '{name}' dilindungi kata sandi dan tidak dapat diproses.")
            } else {
                format!("Gagal membaca PDF '{name}': {msg}")
            }
        })?;
        if src_doc.is_encrypted() {
            return Err(format!(
                "PDF '{name}' dilindungi kata sandi dan tidak dapat diproses."
            ));
        }

        let pages_map = src_doc.get_pages();
        let page_count = pages_map.len() as u32;
        let selected = parse_page_ranges(range_opt.as_deref().unwrap_or(""), page_count)?;

        total_pages = total_pages.saturating_add(selected.len() as u32);
        if total_pages > MAX_PDF_OUTPUT_PAGES {
            return Err(format!(
                "Total halaman output melebihi batas maksimal {MAX_PDF_OUTPUT_PAGES} halaman."
            ));
        }

        let mut id_map: HashMap<ObjectId, ObjectId> = HashMap::new();
        for page_no in selected {
            let src_page_id = *pages_map
                .get(&page_no)
                .ok_or_else(|| format!("Halaman {page_no} tidak ditemukan pada '{name}'."))?;

            let mut src_page_dict = src_doc
                .get_dictionary(src_page_id)
                .map_err(|_| format!("Struktur halaman {page_no} pada '{name}' rusak."))?
                .clone();

            for inherited_key in [
                b"MediaBox".as_slice(),
                b"CropBox".as_slice(),
                b"Resources".as_slice(),
                b"Rotate".as_slice(),
            ] {
                if !src_page_dict.has(inherited_key) {
                    if let Some(val) =
                        collect_inherited_page_attr(&src_doc, src_page_id, inherited_key)
                    {
                        src_page_dict.set(inherited_key, val);
                    }
                }
            }

            let new_page_id = merged.new_object_id();
            id_map.entry(src_page_id).or_insert(new_page_id);

            let mut new_page_dict = Dictionary::new();
            for (k, v) in src_page_dict.iter() {
                if k == b"Parent" {
                    continue;
                }
                let mapped_v = remap_pdf_object(&src_doc, &mut merged, &mut id_map, v.clone());
                new_page_dict.set(k.clone(), mapped_v);
            }
            new_page_dict.set("Type", Object::Name(b"Page".to_vec()));
            new_page_dict.set("Parent", Object::Reference(pages_id));

            merged.set_object(new_page_id, Object::Dictionary(new_page_dict));
            kids.push(Object::Reference(new_page_id));
        }
    }

    let pages_dict = dictionary! {
        "Type" => "Pages",
        "Kids" => kids,
        "Count" => total_pages as i64,
    };
    merged.set_object(pages_id, Object::Dictionary(pages_dict));

    let catalog_dict = dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    };
    merged.set_object(catalog_id, Object::Dictionary(catalog_dict));
    merged.trailer.set("Root", catalog_id);

    merged
        .save(output_path)
        .map_err(|e| format!("Gagal menyimpan hasil PDF: {e}"))?;

    Ok(total_pages)
}

fn read_bounded_zip_entry(
    archive: &mut ZipArchive<File>,
    entry_name: &str,
) -> Result<Vec<u8>, String> {
    let entry = archive
        .by_name(entry_name)
        .map_err(|_| format!("Berkas internal '{entry_name}' tidak ditemukan."))?;
    let mut buf = Vec::new();
    entry
        .take(MAX_SINGLE_XML_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Gagal membaca '{entry_name}': {e}"))?;
    if buf.len() as u64 > MAX_SINGLE_XML_BYTES {
        return Err(format!(
            "Ukuran XML internal '{entry_name}' melebihi batas aman 64 MB."
        ));
    }
    Ok(buf)
}

fn is_skipped_docx_element(name: &[u8]) -> bool {
    matches!(
        name,
        b"w:drawing" | b"w:pict" | b"w:bookmarkStart" | b"w:bookmarkEnd" | b"w:object"
    )
}

fn is_unwrapped_docx_element(name: &[u8]) -> bool {
    matches!(name, b"w:hyperlink")
}

fn extract_docx_body_children(xml_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let xml_str = std::str::from_utf8(xml_bytes)
        .map_err(|_| "Encoding word/document.xml bukan UTF-8 yang valid.".to_string())?;
    let mut reader = XmlReader::from_str(xml_str);
    reader.config_mut().trim_text(false);

    let mut out = Cursor::new(Vec::new());
    let mut writer = XmlWriter::new(&mut out);
    let mut buf = Vec::new();
    let mut in_body = false;
    let mut body_depth: usize = 0;
    let mut skip_depth: usize = 0;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.name().as_ref().as_bytes().to_vec();
                if !in_body {
                    if name == b"w:body" {
                        in_body = true;
                        body_depth = 0;
                    }
                    buf.clear();
                    continue;
                }
                if skip_depth > 0 {
                    skip_depth += 1;
                    buf.clear();
                    continue;
                }
                if (body_depth == 0 && name == b"w:sectPr") || is_skipped_docx_element(&name) {
                    skip_depth = 1;
                    buf.clear();
                    continue;
                }
                body_depth += 1;
                if is_unwrapped_docx_element(&name) {
                    buf.clear();
                    continue;
                }
                writer
                    .write_event(Event::Start(e.into_owned()))
                    .map_err(|err| format!("Gagal menulis XML DOCX: {err}"))?;
            }
            Ok(Event::Empty(e)) => {
                let name = e.name().as_ref().as_bytes().to_vec();
                if !in_body || skip_depth > 0 {
                    buf.clear();
                    continue;
                }
                if (body_depth == 0 && name == b"w:sectPr")
                    || is_skipped_docx_element(&name)
                    || is_unwrapped_docx_element(&name)
                {
                    buf.clear();
                    continue;
                }
                writer
                    .write_event(Event::Empty(e.into_owned()))
                    .map_err(|err| format!("Gagal menulis XML DOCX: {err}"))?;
            }
            Ok(Event::End(e)) => {
                let name = e.name().as_ref().as_bytes().to_vec();
                if !in_body {
                    buf.clear();
                    continue;
                }
                if skip_depth > 0 {
                    skip_depth -= 1;
                    buf.clear();
                    continue;
                }
                if body_depth == 0 && name == b"w:body" {
                    break;
                }
                body_depth = body_depth.saturating_sub(1);
                if is_unwrapped_docx_element(&name) {
                    buf.clear();
                    continue;
                }
                writer
                    .write_event(Event::End(e.into_owned()))
                    .map_err(|err| format!("Gagal menulis XML DOCX: {err}"))?;
            }
            Ok(Event::Eof) => break,
            Ok(ev) => {
                if in_body && skip_depth == 0 {
                    writer
                        .write_event(ev.into_owned())
                        .map_err(|err| format!("Gagal menulis konten XML DOCX: {err}"))?;
                }
            }
            Err(err) => return Err(format!("XML word/document.xml rusak: {err}")),
        }
        buf.clear();
    }

    Ok(out.into_inner())
}

fn split_base_docx_xml(base_xml: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    let xml_str = std::str::from_utf8(base_xml)
        .map_err(|_| "Encoding word/document.xml dokumen pertama bukan UTF-8.".to_string())?;
    let mut reader = XmlReader::from_str(xml_str);
    reader.config_mut().trim_text(false);

    let mut before = Cursor::new(Vec::new());
    let mut after = Cursor::new(Vec::new());
    let mut before_writer = XmlWriter::new(&mut before);
    let mut after_writer = XmlWriter::new(&mut after);

    let mut buf = Vec::new();
    let mut in_body = false;
    let mut body_depth: usize = 0;
    let mut in_trailing_sect_pr = false;
    let mut sect_depth: usize = 0;
    let mut split_done = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.name().as_ref().as_bytes().to_vec();
                let owned = e.into_owned();
                if !in_body {
                    before_writer
                        .write_event(Event::Start(owned))
                        .map_err(|err| format!("Gagal menulis header XML DOCX: {err}"))?;
                    if name == b"w:body" {
                        in_body = true;
                        body_depth = 0;
                    }
                } else if in_trailing_sect_pr {
                    sect_depth += 1;
                    after_writer
                        .write_event(Event::Start(owned))
                        .map_err(|err| format!("Gagal menulis sectPr XML DOCX: {err}"))?;
                } else if split_done {
                    after_writer
                        .write_event(Event::Start(owned))
                        .map_err(|err| format!("Gagal menulis footer XML DOCX: {err}"))?;
                } else if body_depth == 0 && name == b"w:sectPr" {
                    in_trailing_sect_pr = true;
                    sect_depth = 1;
                    split_done = true;
                    after_writer
                        .write_event(Event::Start(owned))
                        .map_err(|err| format!("Gagal menulis sectPr XML DOCX: {err}"))?;
                } else {
                    body_depth += 1;
                    before_writer
                        .write_event(Event::Start(owned))
                        .map_err(|err| format!("Gagal menulis isi XML DOCX: {err}"))?;
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name().as_ref().as_bytes().to_vec();
                let owned = e.into_owned();
                if in_body && !split_done && body_depth == 0 && name == b"w:sectPr" {
                    split_done = true;
                    after_writer
                        .write_event(Event::Empty(owned))
                        .map_err(|err| format!("Gagal menulis sectPr XML DOCX: {err}"))?;
                } else if split_done {
                    after_writer
                        .write_event(Event::Empty(owned))
                        .map_err(|err| format!("Gagal menulis footer XML DOCX: {err}"))?;
                } else {
                    before_writer
                        .write_event(Event::Empty(owned))
                        .map_err(|err| format!("Gagal menulis isi XML DOCX: {err}"))?;
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name().as_ref().as_bytes().to_vec();
                let owned = e.into_owned();
                if in_trailing_sect_pr {
                    sect_depth -= 1;
                    after_writer
                        .write_event(Event::End(owned))
                        .map_err(|err| format!("Gagal menulis sectPr XML DOCX: {err}"))?;
                    if sect_depth == 0 {
                        in_trailing_sect_pr = false;
                    }
                } else if in_body && body_depth == 0 && name == b"w:body" {
                    in_body = false;
                    split_done = true;
                    after_writer
                        .write_event(Event::End(owned))
                        .map_err(|err| format!("Gagal menutup body XML DOCX: {err}"))?;
                } else if split_done {
                    after_writer
                        .write_event(Event::End(owned))
                        .map_err(|err| format!("Gagal menulis footer XML DOCX: {err}"))?;
                } else {
                    if in_body && body_depth > 0 {
                        body_depth -= 1;
                    }
                    before_writer
                        .write_event(Event::End(owned))
                        .map_err(|err| format!("Gagal menulis isi XML DOCX: {err}"))?;
                }
            }
            Ok(Event::Eof) => break,
            Ok(ev) => {
                let target = if split_done {
                    &mut after_writer
                } else {
                    &mut before_writer
                };
                target
                    .write_event(ev.into_owned())
                    .map_err(|err| format!("Gagal menulis XML DOCX: {err}"))?;
            }
            Err(err) => {
                return Err(format!(
                    "XML word/document.xml dokumen pertama rusak: {err}"
                ))
            }
        }
        buf.clear();
    }

    if !split_done {
        return Err("Tag <w:body> tidak ditemukan pada dokumen Word pertama.".to_string());
    }

    let mut after_bytes = after.into_inner();
    if !after_bytes.windows(b"w:body".len()).any(|w| w == b"w:body") {
        let mut fallback = Cursor::new(after_bytes);
        let mut w = XmlWriter::new(&mut fallback);
        w.write_event(Event::End(BytesEnd::new("w:body")))
            .map_err(|err| format!("Gagal menutup body XML DOCX: {err}"))?;
        w.write_event(Event::End(BytesEnd::new("w:document")))
            .map_err(|err| format!("Gagal menutup dokumen XML DOCX: {err}"))?;
        after_bytes = fallback.into_inner();
    }

    Ok((before.into_inner(), after_bytes))
}

pub fn merge_docx_files_to_path<F>(
    paths: &[PathBuf],
    output_path: &Path,
    mut on_progress: F,
) -> Result<u32, String>
where
    F: FnMut(usize, usize, String),
{
    if paths.len() < 2 {
        return Err("Pilih minimal 2 file .docx untuk digabungkan.".to_string());
    }
    if paths.len() > MAX_DOC_BATCH_FILES {
        return Err(format!(
            "Maksimal {MAX_DOC_BATCH_FILES} file per proses penggabungan."
        ));
    }

    let first_path = &paths[0];
    let first_name = resolve_file_name(first_path);
    on_progress(
        1,
        paths.len(),
        format!("Membaca dokumen utama: {first_name}..."),
    );

    let base_file =
        File::open(first_path).map_err(|e| format!("Gagal membuka '{first_name}': {e}"))?;
    let mut base_archive = ZipArchive::new(base_file)
        .map_err(|_| format!("File '{first_name}' bukan arsip DOCX yang valid."))?;
    let base_xml = read_bounded_zip_entry(&mut base_archive, "word/document.xml")?;
    let (mut merged_xml, trailing_xml) = split_base_docx_xml(&base_xml)?;

    for (idx, path) in paths.iter().enumerate().skip(1) {
        let name = resolve_file_name(path);
        on_progress(idx + 1, paths.len(), format!("Menggabungkan: {name}..."));

        let file = File::open(path).map_err(|e| format!("Gagal membuka '{name}': {e}"))?;
        let mut archive = ZipArchive::new(file)
            .map_err(|_| format!("File '{name}' bukan arsip DOCX yang valid."))?;
        let xml = read_bounded_zip_entry(&mut archive, "word/document.xml")?;
        let body_children = extract_docx_body_children(&xml)?;

        merged_xml.extend_from_slice(DOCX_PAGE_BREAK_XML);
        merged_xml.extend_from_slice(&body_children);
    }
    merged_xml.extend_from_slice(&trailing_xml);

    let out_file =
        File::create(output_path).map_err(|e| format!("Gagal membuat file hasil DOCX: {e}"))?;
    let mut zip_out = ZipWriter::new(out_file);

    for i in 0..base_archive.len() {
        let mut entry = base_archive
            .by_index(i)
            .map_err(|_| "Gagal menyalin entri internal DOCX utama.".to_string())?;
        let entry_name = entry.name().to_string();
        let options = SimpleFileOptions::default().compression_method(entry.compression());

        if entry.is_dir() {
            zip_out
                .add_directory(entry_name, options)
                .map_err(|e| format!("Gagal menulis direktori ZIP DOCX: {e}"))?;
            continue;
        }

        zip_out
            .start_file(&entry_name, options)
            .map_err(|e| format!("Gagal memulai entri ZIP '{entry_name}': {e}"))?;
        if entry_name == "word/document.xml" {
            zip_out
                .write_all(&merged_xml)
                .map_err(|e| format!("Gagal menulis word/document.xml gabungan: {e}"))?;
        } else {
            let mut limited = (&mut entry).take(MAX_ZIP_TOTAL_UNCOMPRESSED_BYTES);
            std::io::copy(&mut limited, &mut zip_out)
                .map_err(|e| format!("Gagal menyalin aset DOCX '{entry_name}': {e}"))?;
        }
    }

    zip_out
        .finish()
        .map_err(|e| format!("Gagal menyelesaikan arsip DOCX: {e}"))?;

    Ok(paths.len() as u32)
}

pub fn merge_xlsx_files_to_path<F>(
    items: &[(PathBuf, Option<String>)],
    output_path: &Path,
    mut on_progress: F,
) -> Result<u32, String>
where
    F: FnMut(usize, usize, String),
{
    if items.is_empty() {
        return Err("Pilih minimal 1 file Excel (.xlsx).".to_string());
    }
    if items.len() > MAX_DOC_BATCH_FILES {
        return Err(format!(
            "Maksimal {MAX_DOC_BATCH_FILES} file per proses penggabungan."
        ));
    }

    let mut out_wb = Workbook::new();
    let date_fmt = Format::new().set_num_format("yyyy-mm-dd");
    let datetime_fmt = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
    let mut used_names = HashSet::new();
    let mut total_sheets: u32 = 0;

    for (idx, (path, range_opt)) in items.iter().enumerate() {
        let name = resolve_file_name(path);
        on_progress(idx + 1, items.len(), format!("Memproses Excel: {name}..."));

        let mut wb: Xlsx<_> = open_workbook(path)
            .map_err(|e| format!("Gagal membaca workbook Excel '{name}': {e}"))?;
        let sheet_names = wb.sheet_names();
        let selected =
            parse_page_ranges(range_opt.as_deref().unwrap_or(""), sheet_names.len() as u32)?;

        total_sheets = total_sheets.saturating_add(selected.len() as u32);
        if total_sheets > MAX_XLSX_OUTPUT_SHEETS {
            return Err(format!(
                "Total sheet output melebihi batas maksimal {MAX_XLSX_OUTPUT_SHEETS} sheet."
            ));
        }

        for sheet_idx in selected {
            let src_name = &sheet_names[(sheet_idx - 1) as usize];
            let unique_name = deduplicate_sheet_name(src_name, &mut used_names);
            let range = wb
                .worksheet_range(src_name)
                .map_err(|e| format!("Gagal membaca sheet '{src_name}' dari '{name}': {e}"))?;

            let ws = out_wb.add_worksheet();
            ws.set_name(&unique_name)
                .map_err(|e| format!("Gagal menamai sheet '{unique_name}': {e}"))?;

            if let Some((start_r, start_c)) = range.start() {
                for (r_offset, row) in range.rows().enumerate() {
                    let row_idx = start_r + r_offset as u32;
                    for (c_offset, cell) in row.iter().enumerate() {
                        let col_idx = (start_c + c_offset as u32) as u16;
                        match cell {
                            Data::Empty => {}
                            Data::String(s) => {
                                ws.write_string(row_idx, col_idx, s)
                                    .map_err(|e| format!("Gagal menulis sel teks Excel: {e}"))?;
                            }
                            Data::Float(f) => {
                                ws.write_number(row_idx, col_idx, *f)
                                    .map_err(|e| format!("Gagal menulis sel angka Excel: {e}"))?;
                            }
                            Data::Int(i) => {
                                ws.write_number(row_idx, col_idx, *i as f64).map_err(|e| {
                                    format!("Gagal menulis sel bilangan Excel: {e}")
                                })?;
                            }
                            Data::Bool(b) => {
                                ws.write_boolean(row_idx, col_idx, *b)
                                    .map_err(|e| format!("Gagal menulis sel boolean Excel: {e}"))?;
                            }
                            Data::DateTime(dt) => {
                                let serial = dt.as_f64();
                                if let Ok(excel_dt) = ExcelDateTime::from_serial_datetime(serial) {
                                    let fmt = if (serial - serial.trunc()).abs() < 1e-9 {
                                        &date_fmt
                                    } else {
                                        &datetime_fmt
                                    };
                                    ws.write_datetime_with_format(row_idx, col_idx, &excel_dt, fmt)
                                        .map_err(|e| {
                                            format!("Gagal menulis sel tanggal Excel: {e}")
                                        })?;
                                } else {
                                    ws.write_number(row_idx, col_idx, serial).map_err(|e| {
                                        format!("Gagal menulis serial tanggal: {e}")
                                    })?;
                                }
                            }
                            Data::DateTimeIso(s) | Data::DurationIso(s) => {
                                ws.write_string(row_idx, col_idx, s)
                                    .map_err(|e| format!("Gagal menulis sel waktu ISO: {e}"))?;
                            }
                            Data::Error(err) => {
                                ws.write_string(row_idx, col_idx, format!("#{err:?}"))
                                    .map_err(|e| format!("Gagal menulis error sel Excel: {e}"))?;
                            }
                        }
                    }
                }
            }
        }
    }

    out_wb
        .save(output_path)
        .map_err(|e| format!("Gagal menyimpan hasil Excel: {e}"))?;

    Ok(total_sheets)
}

fn emit_doc_progress(app: &AppHandle, stage: &str, current: usize, total: usize, message: String) {
    let _ = app.emit(
        "doc-merge-progress",
        DocMergeProgress {
            stage: stage.to_string(),
            current,
            total,
            message,
        },
    );
}

pub async fn run_inspect_document_files(
    paths: Vec<String>,
    expected_mode: Option<DocumentMode>,
) -> Result<Vec<DocumentInspectItem>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    if paths.len() > MAX_DOC_BATCH_FILES {
        return Err(format!(
            "Maksimal {MAX_DOC_BATCH_FILES} file dalam satu batch."
        ));
    }

    tokio::task::spawn_blocking(move || {
        let mut results = Vec::with_capacity(paths.len());
        for raw in paths {
            results.push(inspect_single_document(&raw, expected_mode)?);
        }
        Ok(results)
    })
    .await
    .map_err(|e| format!("Task inspeksi dokumen gagal: {e}"))?
}

pub async fn run_merge_and_split_documents(
    app: &AppHandle,
    request: MergeSplitRequest,
) -> Result<MergeSplitResult, String> {
    if request.items.is_empty() {
        return Err("Pilih minimal 1 dokumen untuk diproses.".to_string());
    }
    if request.items.len() > MAX_DOC_BATCH_FILES {
        return Err(format!(
            "Maksimal {MAX_DOC_BATCH_FILES} file per proses penggabungan."
        ));
    }
    if request.mode == DocumentMode::Docx && request.items.len() < 2 {
        return Err("Pilih minimal 2 file .docx untuk digabungkan.".to_string());
    }

    let output_stem =
        resolve_output_stem(request.output_name.as_deref(), &request.items, request.mode);
    let ext = request.mode.ext();
    let mode = request.mode;

    let downloads_dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("Gagal mengakses folder Downloads: {e}"))?;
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

    let staged_out = staging_dir.join(format!("merged.{ext}"));
    let app_handle = app.clone();
    let items = request.items;

    let task_res = tokio::task::spawn_blocking(move || {
        let mut validated = Vec::with_capacity(items.len());
        for item in &items {
            let (path, _, _) = validate_document_file(&item.path, Some(mode))?;
            validated.push((path, item.page_range.clone()));
        }

        let total_pages = match mode {
            DocumentMode::Pdf => {
                merge_split_pdfs_to_path(&validated, &staged_out, |cur, tot, msg| {
                    emit_doc_progress(&app_handle, "processing", cur, tot, msg);
                })?
            }
            DocumentMode::Docx => {
                let paths: Vec<PathBuf> = validated.iter().map(|(p, _)| p.clone()).collect();
                merge_docx_files_to_path(&paths, &staged_out, |cur, tot, msg| {
                    emit_doc_progress(&app_handle, "processing", cur, tot, msg);
                })?
            }
            DocumentMode::Xlsx => {
                merge_xlsx_files_to_path(&validated, &staged_out, |cur, tot, msg| {
                    emit_doc_progress(&app_handle, "processing", cur, tot, msg);
                })?
            }
        };

        emit_doc_progress(
            &app_handle,
            "finalizing",
            validated.len(),
            validated.len(),
            "Menyimpan hasil ke folder Downloads...".to_string(),
        );

        let dest = write_staged_to_downloads(&downloads_dir, &staged_out, &output_stem, ext)?;
        let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);

        emit_doc_progress(
            &app_handle,
            "done",
            validated.len(),
            validated.len(),
            "Dokumen berhasil disimpan.".to_string(),
        );

        Ok(MergeSplitResult {
            output_path: dest.to_string_lossy().into_owned(),
            output_format: mode,
            total_pages,
            size_bytes,
        })
    })
    .await
    .map_err(|e| format!("Task penggabungan dokumen gagal: {e}"))?;

    cleanup_staging_with_retry(&staging_dir).await;
    task_res
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_dir(prefix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{prefix}_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn create_dummy_pdf(path: &Path, page_count: u32) {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let catalog_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });

        let mut kids = Vec::new();
        for i in 1..=page_count {
            let content_bytes = format!("BT /F1 18 Tf 72 720 Td (Page {i}) Tj ET").into_bytes();
            let content_id = doc.add_object(Stream::new(dictionary! {}, content_bytes));
            let resources_id = doc.add_object(dictionary! {
                "Font" => dictionary! { "F1" => font_id },
            });
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Resources" => resources_id,
                "Contents" => content_id,
            });
            kids.push(Object::Reference(page_id));
        }

        doc.set_object(
            pages_id,
            dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => page_count as i64,
            },
        );
        doc.set_object(
            catalog_id,
            dictionary! {
                "Type" => "Catalog",
                "Pages" => pages_id,
            },
        );
        doc.trailer.set("Root", catalog_id);
        doc.save(path).unwrap();
    }

    fn create_dummy_docx(path: &Path, text: &str) {
        let file = File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default();

        zip.start_file("[Content_Types].xml", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#,
        )
        .unwrap();

        zip.start_file("word/document.xml", opts).unwrap();
        let doc_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p><w:sectPr/></w:body></w:document>"#
        );
        zip.write_all(doc_xml.as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    fn create_dummy_xlsx(path: &Path, sheets: &[(&str, &str)]) {
        let mut wb = Workbook::new();
        for (name, val) in sheets {
            let ws = wb.add_worksheet();
            ws.set_name(*name).unwrap();
            ws.write_string(0, 0, *val).unwrap();
        }
        wb.save(path).unwrap();
    }

    #[test]
    fn parses_page_ranges_valid_and_invalid_cases() {
        assert_eq!(parse_page_ranges("", 4).unwrap(), vec![1, 2, 3, 4]);
        assert_eq!(parse_page_ranges("   ", 3).unwrap(), vec![1, 2, 3]);
        assert_eq!(parse_page_ranges("5", 10).unwrap(), vec![5]);
        assert_eq!(parse_page_ranges("2-4", 5).unwrap(), vec![2, 3, 4]);
        assert_eq!(
            parse_page_ranges("1, 3, 5-7, 2", 10).unwrap(),
            vec![1, 3, 5, 6, 7, 2]
        );

        assert!(parse_page_ranges("0", 5).is_err());
        assert!(parse_page_ranges("0-3", 5).is_err());
        assert!(parse_page_ranges("10-5", 12).is_err());
        assert!(parse_page_ranges("1-6", 5).is_err());
        assert!(parse_page_ranges("-2", 5).is_err());
        assert!(parse_page_ranges("abc", 5).is_err());
        assert!(parse_page_ranges("1,,3", 5).is_err());
        assert!(parse_page_ranges("1-2-3", 5).is_err());
        assert!(parse_page_ranges("", 0).is_err());
    }

    #[test]
    fn merges_two_pdfs_and_splits_five_page_pdf() {
        let dir = temp_dir("unduhin_doc_pdf");
        let p1 = dir.join("a.pdf");
        let p2 = dir.join("b.pdf");
        let p5 = dir.join("five.pdf");
        let merged_out = dir.join("merged.pdf");
        let split_out = dir.join("split.pdf");

        create_dummy_pdf(&p1, 2);
        create_dummy_pdf(&p2, 3);
        create_dummy_pdf(&p5, 5);

        let merged_pages =
            merge_split_pdfs_to_path(&[(p1, None), (p2, None)], &merged_out, |_, _, _| {}).unwrap();
        assert_eq!(merged_pages, 5);
        assert_eq!(Document::load(&merged_out).unwrap().get_pages().len(), 5);

        let split_pages =
            merge_split_pdfs_to_path(&[(p5, Some("2-4".to_string()))], &split_out, |_, _, _| {})
                .unwrap();
        assert_eq!(split_pages, 3);
        assert_eq!(Document::load(&split_out).unwrap().get_pages().len(), 3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merges_two_docx_files_with_page_break() {
        let dir = temp_dir("unduhin_doc_docx");
        let d1 = dir.join("first.docx");
        let d2 = dir.join("second.docx");
        let out = dir.join("merged.docx");

        create_dummy_docx(&d1, "DokumenPertama");
        create_dummy_docx(&d2, "DokumenKedua");

        let count = merge_docx_files_to_path(&[d1, d2], &out, |_, _, _| {}).unwrap();
        assert_eq!(count, 2);

        let mut archive = ZipArchive::new(File::open(&out).unwrap()).unwrap();
        let xml_bytes = read_bounded_zip_entry(&mut archive, "word/document.xml").unwrap();
        let xml = String::from_utf8(xml_bytes).unwrap();
        assert!(xml.contains("DokumenPertama"));
        assert!(xml.contains("DokumenKedua"));
        assert!(xml.contains(r#"w:br w:type="page""#));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merges_xlsx_files_with_sheet_deduplication_and_31_char_cap() {
        let dir = temp_dir("unduhin_doc_xlsx");
        let long_name = "ABCDEFGHIJKLMNOPQRSTUVWXYZ12345";
        assert_eq!(long_name.len(), 31);

        let x1 = dir.join("one.xlsx");
        let x2 = dir.join("two.xlsx");
        let out = dir.join("merged.xlsx");

        create_dummy_xlsx(&x1, &[("Sheet1", "Alpha"), (long_name, "LongA")]);
        create_dummy_xlsx(&x2, &[("Sheet1", "Beta"), (long_name, "LongB")]);

        let total_sheets =
            merge_xlsx_files_to_path(&[(x1, None), (x2, None)], &out, |_, _, _| {}).unwrap();
        assert_eq!(total_sheets, 4);

        let mut wb: Xlsx<_> = open_workbook(&out).unwrap();
        let names = wb.sheet_names();
        assert_eq!(names.len(), 4);
        assert!(names.iter().all(|n| n.chars().count() <= 31));
        assert_eq!(names[0], "Sheet1");
        assert_eq!(names[2], "Sheet1 (2)");
        assert_ne!(names[1], names[3]);

        let r_beta = wb.worksheet_range(&names[2]).unwrap();
        assert_eq!(r_beta.get((0, 0)), Some(&Data::String("Beta".to_string())));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_fake_magic_bytes_and_invalid_zip_structures() {
        let dir = temp_dir("unduhin_doc_val");

        let fake_pdf = dir.join("fake.pdf");
        fs::write(&fake_pdf, b"plain text not pdf").unwrap();
        assert!(
            validate_document_file(fake_pdf.to_str().unwrap(), Some(DocumentMode::Pdf)).is_err()
        );

        let fake_docx = dir.join("fake.docx");
        fs::write(&fake_docx, b"not a zip archive").unwrap();
        assert!(
            validate_document_file(fake_docx.to_str().unwrap(), Some(DocumentMode::Docx)).is_err()
        );

        let fake_xlsx = dir.join("fake.xlsx");
        fs::write(&fake_xlsx, b"not a zip archive").unwrap();
        assert!(
            validate_document_file(fake_xlsx.to_str().unwrap(), Some(DocumentMode::Xlsx)).is_err()
        );

        // Valid ZIP missing required XML entry
        let empty_zip_docx = dir.join("empty.docx");
        {
            let mut z = ZipWriter::new(File::create(&empty_zip_docx).unwrap());
            z.start_file("hello.txt", SimpleFileOptions::default())
                .unwrap();
            z.write_all(b"hi").unwrap();
            z.finish().unwrap();
        }
        assert!(
            validate_document_file(empty_zip_docx.to_str().unwrap(), Some(DocumentMode::Docx))
                .is_err()
        );

        let empty_zip_xlsx = dir.join("empty.xlsx");
        fs::copy(&empty_zip_docx, &empty_zip_xlsx).unwrap();
        assert!(
            validate_document_file(empty_zip_xlsx.to_str().unwrap(), Some(DocumentMode::Xlsx))
                .is_err()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitizes_reserved_windows_output_name() {
        let items = vec![MergeSplitItem {
            path: "a.pdf".to_string(),
            page_range: None,
        }];
        assert_eq!(
            resolve_output_stem(Some("CON"), &items, DocumentMode::Pdf),
            "media_CON"
        );
        assert_eq!(
            resolve_output_stem(Some("Laporan.pdf"), &items, DocumentMode::Pdf),
            "Laporan"
        );
    }
}
