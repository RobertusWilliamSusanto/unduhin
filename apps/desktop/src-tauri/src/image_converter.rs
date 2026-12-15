use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Component, Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader, Limits, Rgb, RgbImage};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref};
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::validator::{resolve_unique_destination_with_allowed, sanitize_filename};

pub const MAX_IMAGE_FILE_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_IMAGE_DIMENSION: u32 = 16_384;
pub const MAX_DECODE_ALLOC_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_BATCH_IMAGES: usize = 50;
pub const MAX_PDF_FILE_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_PDF_EXPORT_PAGES: u32 = 50;

const ALLOWED_IMAGE_INPUT_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "ico"];
const ALLOWED_IMAGE_OUTPUT_EXTS: &[&str] = &["jpg", "png", "webp", "bmp", "ico", "pdf"];
const PDF_EXTS: &[&str] = &["png", "jpg", "webp"];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ImageOutputFormat {
    Jpg,
    Png,
    Webp,
    Bmp,
    Ico,
    Pdf,
}

impl ImageOutputFormat {
    fn ext(self) -> &'static str {
        match self {
            Self::Jpg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Bmp => "bmp",
            Self::Ico => "ico",
            Self::Pdf => "pdf",
        }
    }
}

pub fn validate_image_input(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Path gambar tidak boleh kosong.".to_string());
    }

    let path = PathBuf::from(trimmed);
    let meta = fs::metadata(&path)
        .map_err(|_| format!("File gambar tidak ditemukan: {}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("Bukan file gambar yang valid: {}", path.display()));
    }
    if meta.len() == 0 {
        return Err(format!("File gambar kosong: {}", path.display()));
    }
    if meta.len() > MAX_IMAGE_FILE_BYTES {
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
    if !ALLOWED_IMAGE_INPUT_EXTS.contains(&ext.as_str()) {
        return Err(format!(
            "Format '.{ext}' tidak didukung. Gunakan jpg, jpeg, png, webp, bmp, atau ico."
        ));
    }

    Ok(path)
}

fn decode_image_with_limits(
    path: &Path,
    max_dim: u32,
    max_alloc: u64,
) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::open(path)
        .map_err(|e| format!("Gagal membuka gambar '{}': {e}", path.display()))?
        .with_guessed_format()
        .map_err(|e| format!("Gagal mendeteksi format gambar '{}': {e}", path.display()))?;

    let mut limits = Limits::default();
    limits.max_image_width = Some(max_dim);
    limits.max_image_height = Some(max_dim);
    limits.max_alloc = Some(max_alloc);
    reader.limits(limits);

    reader
        .decode()
        .map_err(|e| format!("Gagal mendekode gambar '{}': {e}", path.display()))
}

fn flatten_to_rgb8(img: &DynamicImage) -> RgbImage {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = f32::from(px[3]) / 255.0;
        let inv = 1.0 - a;
        let r = (f32::from(px[0]) * a + 255.0 * inv).round() as u8;
        let g = (f32::from(px[1]) * a + 255.0 * inv).round() as u8;
        let b = (f32::from(px[2]) * a + 255.0 * inv).round() as u8;
        rgb.put_pixel(x, y, Rgb([r, g, b]));
    }
    rgb
}

fn encode_jpeg_bytes(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let rgb = flatten_to_rgb8(img);
    let mut buf = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut buf, quality);
    DynamicImage::ImageRgb8(rgb)
        .write_with_encoder(encoder)
        .map_err(|e| format!("Gagal mengenkode JPEG: {e}"))?;
    Ok(buf)
}

fn convert_single_image_to_dir(
    src: &Path,
    dest_dir: &Path,
    format: ImageOutputFormat,
) -> Result<PathBuf, String> {
    let img = decode_image_with_limits(src, MAX_IMAGE_DIMENSION, MAX_DECODE_ALLOC_BYTES)?;
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unduhin_gambar");
    let dest = resolve_unique_destination_with_allowed(
        dest_dir,
        stem,
        format.ext(),
        ALLOWED_IMAGE_OUTPUT_EXTS,
    )?;

    let write_result = match format {
        ImageOutputFormat::Jpg => {
            let bytes = encode_jpeg_bytes(&img, 90)?;
            fs::write(&dest, bytes).map_err(|e| format!("Gagal menyimpan JPG: {e}"))
        }
        ImageOutputFormat::Png => {
            let file = File::create(&dest).map_err(|e| format!("Gagal membuat PNG: {e}"))?;
            let mut writer = BufWriter::new(file);
            img.write_to(&mut writer, ImageFormat::Png)
                .map_err(|e| format!("Gagal menyimpan PNG: {e}"))
        }
        ImageOutputFormat::Webp => {
            let file = File::create(&dest).map_err(|e| format!("Gagal membuat WEBP: {e}"))?;
            let mut writer = BufWriter::new(file);
            img.write_to(&mut writer, ImageFormat::WebP)
                .map_err(|e| format!("Gagal menyimpan WEBP: {e}"))
        }
        ImageOutputFormat::Bmp => {
            let file = File::create(&dest).map_err(|e| format!("Gagal membuat BMP: {e}"))?;
            let mut writer = BufWriter::new(file);
            let rgb = flatten_to_rgb8(&img);
            DynamicImage::ImageRgb8(rgb)
                .write_to(&mut writer, ImageFormat::Bmp)
                .map_err(|e| format!("Gagal menyimpan BMP: {e}"))
        }
        ImageOutputFormat::Ico => {
            let resized = if img.width() > 256 || img.height() > 256 {
                img.resize(256, 256, FilterType::Lanczos3)
            } else {
                img
            };
            let file = File::create(&dest).map_err(|e| format!("Gagal membuat ICO: {e}"))?;
            let mut writer = BufWriter::new(file);
            resized
                .write_to(&mut writer, ImageFormat::Ico)
                .map_err(|e| format!("Gagal menyimpan ICO: {e}"))
        }
        ImageOutputFormat::Pdf => Err("Gunakan fungsi penggabungan PDF.".to_string()),
    };

    if write_result.is_err() {
        let _ = fs::remove_file(&dest);
    }
    write_result?;
    Ok(dest)
}

fn fit_image_in_page(img_w: u32, img_h: u32) -> (f32, f32, f32, f32, f32, f32) {
    // A4 dimensions in PDF points (72 dpi): 595 x 842
    let (page_w, page_h) = if img_w > img_h {
        (842.0_f32, 595.0_f32)
    } else {
        (595.0_f32, 842.0_f32)
    };
    let margin = 24.0_f32;
    let max_w = page_w - 2.0 * margin;
    let max_h = page_h - 2.0 * margin;

    let iw = (img_w.max(1)) as f32;
    let ih = (img_h.max(1)) as f32;
    let scale = (max_w / iw).min(max_h / ih);
    let draw_w = iw * scale;
    let draw_h = ih * scale;
    let offset_x = (page_w - draw_w) / 2.0;
    let offset_y = (page_h - draw_h) / 2.0;
    (page_w, page_h, draw_w, draw_h, offset_x, offset_y)
}

fn merge_images_to_pdf(sources: &[PathBuf], dest_dir: &Path) -> Result<PathBuf, String> {
    if sources.is_empty() {
        return Err("Pilih minimal satu gambar untuk dibuat PDF.".to_string());
    }

    struct EncodedPage {
        jpeg: Vec<u8>,
        width: u32,
        height: u32,
    }

    let mut pages_data = Vec::with_capacity(sources.len());
    for src in sources {
        let img = decode_image_with_limits(src, MAX_IMAGE_DIMENSION, MAX_DECODE_ALLOC_BYTES)?;
        let width = img.width();
        let height = img.height();
        let jpeg = encode_jpeg_bytes(&img, 88)?;
        pages_data.push(EncodedPage {
            jpeg,
            width,
            height,
        });
    }

    let mut pdf = Pdf::new();
    let catalog_id = Ref::new(1);
    let page_tree_id = Ref::new(2);
    let mut next_id = 3_i32;

    let mut page_refs = Vec::with_capacity(pages_data.len());
    for _ in &pages_data {
        let page_id = Ref::new(next_id);
        let image_id = Ref::new(next_id + 1);
        let content_id = Ref::new(next_id + 2);
        next_id += 3;
        page_refs.push((page_id, image_id, content_id));
    }

    pdf.catalog(catalog_id).pages(page_tree_id);
    let kid_ids: Vec<Ref> = page_refs.iter().map(|(p, _, _)| *p).collect();
    pdf.pages(page_tree_id)
        .kids(kid_ids.iter().copied())
        .count(kid_ids.len() as i32);

    let image_name = Name(b"Im1");
    for (entry, (page_id, image_id, content_id)) in pages_data.iter().zip(page_refs.iter()) {
        let (page_w, page_h, draw_w, draw_h, off_x, off_y) =
            fit_image_in_page(entry.width, entry.height);

        let mut page = pdf.page(*page_id);
        page.media_box(Rect::new(0.0, 0.0, page_w, page_h));
        page.parent(page_tree_id);
        page.contents(*content_id);
        page.resources().x_objects().pair(image_name, *image_id);
        page.finish();

        let mut image_obj = pdf.image_xobject(*image_id, &entry.jpeg);
        image_obj.filter(Filter::DctDecode);
        image_obj.width(entry.width as i32);
        image_obj.height(entry.height as i32);
        image_obj.color_space().device_rgb();
        image_obj.bits_per_component(8);
        image_obj.finish();

        let mut content = Content::new();
        content.save_state();
        content.transform([draw_w, 0.0, 0.0, draw_h, off_x, off_y]);
        content.x_object(image_name);
        content.restore_state();
        pdf.stream(*content_id, &content.finish());
    }

    let first_stem = sources[0]
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unduhin_gambar");
    let stem = if sources.len() == 1 {
        first_stem.to_string()
    } else {
        format!("{first_stem}_gabungan")
    };

    let dest =
        resolve_unique_destination_with_allowed(dest_dir, &stem, "pdf", ALLOWED_IMAGE_OUTPUT_EXTS)?;
    fs::write(&dest, pdf.finish()).map_err(|e| format!("Gagal menulis file PDF: {e}"))?;
    Ok(dest)
}

pub async fn run_convert_images(
    app: &AppHandle,
    input_paths: Vec<String>,
    format: ImageOutputFormat,
) -> Result<Vec<String>, String> {
    if input_paths.is_empty() {
        return Err("Pilih minimal satu file gambar.".to_string());
    }
    if input_paths.len() > MAX_BATCH_IMAGES {
        return Err(format!(
            "Maksimal {MAX_BATCH_IMAGES} gambar dalam satu kali konversi."
        ));
    }

    let mut validated = Vec::with_capacity(input_paths.len());
    for raw in input_paths {
        validated.push(validate_image_input(&raw)?);
    }

    let downloads_dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("Gagal mengakses folder Downloads: {e}"))?;
    tokio::fs::create_dir_all(&downloads_dir)
        .await
        .map_err(|e| format!("Gagal menyiapkan folder Downloads: {e}"))?;

    tokio::task::spawn_blocking(move || {
        if format == ImageOutputFormat::Pdf {
            let out = merge_images_to_pdf(&validated, &downloads_dir)?;
            Ok(vec![out.to_string_lossy().into_owned()])
        } else {
            let mut outputs = Vec::with_capacity(validated.len());
            for src in validated {
                let out = convert_single_image_to_dir(&src, &downloads_dir, format)?;
                outputs.push(out.to_string_lossy().into_owned());
            }
            Ok(outputs)
        }
    })
    .await
    .map_err(|e| format!("Task konversi gambar gagal: {e}"))?
}

pub fn read_pdf_bytes_from_path(raw_path: &str) -> Result<Vec<u8>, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Path PDF tidak boleh kosong.".to_string());
    }

    let path = PathBuf::from(trimmed);
    let meta = fs::metadata(&path)
        .map_err(|_| format!("File PDF tidak ditemukan: {}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("Bukan file PDF yang valid: {}", path.display()));
    }
    if meta.len() == 0 {
        return Err("File PDF kosong.".to_string());
    }
    if meta.len() > MAX_PDF_FILE_BYTES {
        return Err("Ukuran file PDF melebihi batas aman 50 MB.".to_string());
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if ext != "pdf" {
        return Err("Hanya file berekstensi .pdf yang diizinkan.".to_string());
    }

    let bytes = fs::read(&path).map_err(|e| format!("Gagal membaca file PDF: {e}"))?;
    if !bytes.starts_with(b"%PDF-") {
        return Err("File bukan dokumen PDF yang valid.".to_string());
    }
    Ok(bytes)
}

pub async fn run_read_pdf_bytes(path: String) -> Result<Vec<u8>, String> {
    tokio::task::spawn_blocking(move || read_pdf_bytes_from_path(&path))
        .await
        .map_err(|e| format!("Task pembacaan PDF gagal: {e}"))?
}

pub fn prepare_pdf_export_dir_in(
    downloads_dir: &Path,
    pdf_path: &str,
    page_count: u32,
) -> Result<PathBuf, String> {
    if !(1..=MAX_PDF_EXPORT_PAGES).contains(&page_count) {
        return Err(format!(
            "Jumlah halaman PDF harus antara 1 sampai {MAX_PDF_EXPORT_PAGES} halaman."
        ));
    }

    fs::create_dir_all(downloads_dir)
        .map_err(|e| format!("Gagal menyiapkan folder Downloads: {e}"))?;

    if page_count == 1 {
        return Ok(downloads_dir.to_path_buf());
    }

    let stem = Path::new(pdf_path.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unduhin_pdf");
    let safe_stem = sanitize_filename(stem);

    for idx in 0..=9999u32 {
        let folder_name = if idx == 0 {
            safe_stem.clone()
        } else {
            format!("{safe_stem} ({idx})")
        };
        let rel = Path::new(&folder_name);
        if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err("Nama folder tujuan tidak aman.".to_string());
        }
        let candidate = downloads_dir.join(rel);
        if candidate.parent() != Some(downloads_dir) {
            return Err("Folder tujuan keluar dari folder Downloads.".to_string());
        }
        if !candidate.exists() {
            fs::create_dir(&candidate)
                .map_err(|e| format!("Gagal membuat folder ekspor PDF: {e}"))?;
            return Ok(candidate);
        }
    }

    Err("Terlalu banyak folder dengan nama sama di folder Downloads.".to_string())
}

pub async fn run_prepare_pdf_export_dir(
    app: &AppHandle,
    pdf_path: String,
    page_count: u32,
) -> Result<String, String> {
    let downloads_dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("Gagal mengakses folder Downloads: {e}"))?;
    tokio::task::spawn_blocking(move || {
        let dir = prepare_pdf_export_dir_in(&downloads_dir, &pdf_path, page_count)?;
        Ok(dir.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("Task persiapan folder ekspor gagal: {e}"))?
}

pub fn save_rendered_pdf_page_in(
    downloads_dir: &Path,
    export_dir: &Path,
    page_number: u32,
    format: &str,
    data: &[u8],
) -> Result<PathBuf, String> {
    if !(1..=MAX_PDF_EXPORT_PAGES).contains(&page_number) {
        return Err(format!(
            "Nomor halaman tidak valid (maksimal {MAX_PDF_EXPORT_PAGES})."
        ));
    }

    let ext = format.trim().to_ascii_lowercase();
    if !PDF_EXTS.contains(&ext.as_str()) {
        return Err("Format output halaman PDF hanya mendukung png, jpg, atau webp.".to_string());
    }
    if data.is_empty() || data.len() as u64 > MAX_IMAGE_FILE_BYTES {
        return Err("Data gambar halaman PDF tidak valid atau terlalu besar.".to_string());
    }

    let canon_downloads = downloads_dir
        .canonicalize()
        .map_err(|e| format!("Folder Downloads tidak valid: {e}"))?;
    let canon_export = export_dir
        .canonicalize()
        .map_err(|e| format!("Folder ekspor tidak ditemukan: {e}"))?;
    if !canon_export.starts_with(&canon_downloads) || !canon_export.is_dir() {
        return Err("Folder ekspor berada di luar folder Downloads.".to_string());
    }

    let stem = format!("halaman-{page_number:02}");
    let dest = resolve_unique_destination_with_allowed(&canon_export, &stem, &ext, PDF_EXTS)?;
    fs::write(&dest, data).map_err(|e| format!("Gagal menyimpan halaman {page_number}: {e}"))?;
    Ok(dest)
}

pub async fn run_save_rendered_pdf_page(
    app: &AppHandle,
    export_dir: String,
    page_number: u32,
    format: String,
    data: Vec<u8>,
) -> Result<String, String> {
    let downloads_dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("Gagal mengakses folder Downloads: {e}"))?;
    tokio::task::spawn_blocking(move || {
        let out = save_rendered_pdf_page_in(
            &downloads_dir,
            Path::new(&export_dir),
            page_number,
            &format,
            &data,
        )?;
        Ok(out.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("Task penyimpanan halaman PDF gagal: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn create_sample_png(path: &Path, w: u32, h: u32) {
        let mut img = RgbaImage::new(w, h);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = Rgba([(x % 255) as u8, (y % 255) as u8, 128, 200]);
        }
        img.save_with_format(path, ImageFormat::Png).unwrap();
    }

    #[test]
    fn validates_image_extensions_and_rejects_bad_files() {
        let dir = std::env::temp_dir().join(format!("unduhin_img_val_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let png = dir.join("sample.png");
        create_sample_png(&png, 16, 16);
        assert!(validate_image_input(png.to_str().unwrap()).is_ok());

        let empty = dir.join("empty.jpg");
        fs::write(&empty, b"").unwrap();
        assert!(validate_image_input(empty.to_str().unwrap()).is_err());

        let bad_ext = dir.join("note.txt");
        fs::write(&bad_ext, b"hello").unwrap();
        assert!(validate_image_input(bad_ext.to_str().unwrap()).is_err());
        assert!(validate_image_input(dir.join("missing.png").to_str().unwrap()).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn converts_images_including_resized_ico_and_respects_limits() {
        let dir = std::env::temp_dir().join(format!("unduhin_img_conv_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let src = dir.join("banner.png");
        create_sample_png(&src, 320, 200);

        let jpg = convert_single_image_to_dir(&src, &dir, ImageOutputFormat::Jpg).unwrap();
        assert!(jpg.is_file());

        let webp = convert_single_image_to_dir(&src, &dir, ImageOutputFormat::Webp).unwrap();
        assert!(webp.is_file());

        let bmp = convert_single_image_to_dir(&src, &dir, ImageOutputFormat::Bmp).unwrap();
        assert!(bmp.is_file());

        let ico = convert_single_image_to_dir(&src, &dir, ImageOutputFormat::Ico).unwrap();
        let ico_decoded = ImageReader::open(&ico).unwrap().decode().unwrap();
        assert!(ico_decoded.width() <= 256 && ico_decoded.height() <= 256);

        // Enforce dimension limit against decompression bombs
        assert!(decode_image_with_limits(&src, 100, MAX_DECODE_ALLOC_BYTES).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merges_multiple_images_into_valid_pdf_with_anticollision() {
        let dir = std::env::temp_dir().join(format!("unduhin_pdf_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let p1 = dir.join("page1.png");
        let p2 = dir.join("page2.png");
        create_sample_png(&p1, 120, 240);
        create_sample_png(&p2, 240, 120);

        let pdf1 = merge_images_to_pdf(&[p1.clone(), p2.clone()], &dir).unwrap();
        assert_eq!(
            pdf1.file_name().unwrap().to_str().unwrap(),
            "page1_gabungan.pdf"
        );

        let bytes = fs::read(&pdf1).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Count 2"));
        assert!(text.contains("/DCTDecode"));
        assert!(text.trim_end().ends_with("%%EOF"));

        let pdf2 = merge_images_to_pdf(&[p1, p2], &dir).unwrap();
        assert_eq!(
            pdf2.file_name().unwrap().to_str().unwrap(),
            "page1_gabungan (1).pdf"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_valid_pdf_and_rejects_invalid_pdf_inputs() {
        let dir = std::env::temp_dir().join(format!("unduhin_pdf_read_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let valid = dir.join("doc.pdf");
        fs::write(&valid, b"%PDF-1.4\n%%EOF").unwrap();
        assert!(read_pdf_bytes_from_path(valid.to_str().unwrap()).is_ok());

        let bad_magic = dir.join("fake.pdf");
        fs::write(&bad_magic, b"NOTPDF").unwrap();
        assert!(read_pdf_bytes_from_path(bad_magic.to_str().unwrap()).is_err());

        let bad_ext = dir.join("doc.txt");
        fs::write(&bad_ext, b"%PDF-1.4").unwrap();
        assert!(read_pdf_bytes_from_path(bad_ext.to_str().unwrap()).is_err());

        let empty = dir.join("empty.pdf");
        fs::write(&empty, b"").unwrap();
        assert!(read_pdf_bytes_from_path(empty.to_str().unwrap()).is_err());
        assert!(read_pdf_bytes_from_path(dir.join("missing.pdf").to_str().unwrap()).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prepares_pdf_export_dir_with_subfolder_and_anticollision() {
        let dl = std::env::temp_dir().join(format!("unduhin_pdf_dl_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dl).unwrap();

        let single = prepare_pdf_export_dir_in(&dl, "C:\\docs\\Surat.pdf", 1).unwrap();
        assert_eq!(single, dl);

        let sub1 = prepare_pdf_export_dir_in(&dl, "C:\\docs\\Laporan.pdf", 3).unwrap();
        assert_eq!(sub1.file_name().unwrap().to_str().unwrap(), "Laporan");
        assert!(sub1.is_dir());

        let sub2 = prepare_pdf_export_dir_in(&dl, "C:\\docs\\Laporan.pdf", 3).unwrap();
        assert_eq!(sub2.file_name().unwrap().to_str().unwrap(), "Laporan (1)");
        assert!(sub2.is_dir());

        assert!(prepare_pdf_export_dir_in(&dl, "Laporan.pdf", 0).is_err());
        assert!(prepare_pdf_export_dir_in(&dl, "Laporan.pdf", 51).is_err());

        let _ = fs::remove_dir_all(&dl);
    }

    #[test]
    fn saves_pdf_page_with_containment_and_format_allowlist() {
        let root = std::env::temp_dir().join(format!("unduhin_pdf_save_{}", uuid::Uuid::new_v4()));
        let dl = root.join("Downloads");
        let outside = root.join("Outside");
        fs::create_dir_all(&dl).unwrap();
        fs::create_dir_all(&outside).unwrap();

        let sub = prepare_pdf_export_dir_in(&dl, "Berkas.pdf", 2).unwrap();
        let out = save_rendered_pdf_page_in(&dl, &sub, 1, "png", b"png-bytes").unwrap();
        assert_eq!(out.file_name().unwrap().to_str().unwrap(), "halaman-01.png");
        assert!(out.is_file());

        // Traversal outside Downloads must be rejected
        assert!(save_rendered_pdf_page_in(&dl, &outside, 1, "png", b"bad").is_err());
        // Disallowed extension must be rejected
        assert!(save_rendered_pdf_page_in(&dl, &sub, 2, "exe", b"mz").is_err());

        let _ = fs::remove_dir_all(&root);
    }
}
