use std::path::{Component, Path, PathBuf};
use url::Url;

const ALLOWED_HOSTS: &[&str] = &[
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtu.be",
];

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn is_valid_video_id(id: &str) -> bool {
    (6..=20).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn validate_youtube_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL YouTube tidak boleh kosong.".to_string());
    }
    if trimmed.contains('\\') || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("URL mengandung karakter tidak valid.".to_string());
    }

    let parsed = Url::parse(trimmed).map_err(|_| "Format URL tidak valid.".to_string())?;

    if parsed.scheme() != "https" {
        return Err("Hanya URL https:// yang diizinkan.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL tidak boleh mengandung kredensial.".to_string());
    }
    if parsed.port().is_some() {
        return Err("Port kustom tidak diizinkan pada URL.".to_string());
    }

    let host = parsed
        .host_str()
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| "Host URL tidak ditemukan.".to_string())?;
    if !ALLOWED_HOSTS.contains(&host.as_str()) {
        return Err(
            "Hanya domain resmi YouTube (youtube.com / youtu.be) yang didukung.".to_string(),
        );
    }

    for (key, _) in parsed.query_pairs() {
        if matches!(key.as_ref(), "list" | "index" | "start_radio") {
            return Err("Playlist tidak didukung; masukkan URL satu video.".to_string());
        }
    }

    let path = parsed.path();
    let lower_path = path.to_ascii_lowercase();
    for blocked in [
        "/playlist",
        "/live",
        "/channel",
        "/c/",
        "/user/",
        "/@",
        "/feed",
        "/results",
    ] {
        if lower_path.starts_with(blocked) {
            return Err(
                "Hanya URL video tunggal YouTube (bukan playlist, live, atau kanal) yang diizinkan."
                    .to_string(),
            );
        }
    }

    let video_id = if host == "youtu.be" {
        let segs: Vec<&str> = path.trim_matches('/').split('/').collect();
        if segs.len() == 1 && is_valid_video_id(segs[0]) {
            segs[0].to_string()
        } else {
            return Err("ID video pada tautan youtu.be tidak valid.".to_string());
        }
    } else if lower_path == "/watch" {
        parsed
            .query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned())
            .filter(|id| is_valid_video_id(id))
            .ok_or_else(|| {
                "Parameter video (?v=...) tidak ditemukan atau tidak valid.".to_string()
            })?
    } else if let Some(rest) = path
        .strip_prefix("/shorts/")
        .or_else(|| path.strip_prefix("/embed/"))
    {
        let seg = rest.split('/').next().unwrap_or("");
        if is_valid_video_id(seg) {
            seg.to_string()
        } else {
            return Err("ID video YouTube tidak valid.".to_string());
        }
    } else {
        return Err(
            "Gunakan tautan video YouTube (/watch?v=..., /shorts/..., atau youtu.be/...)."
                .to_string(),
        );
    };

    Ok(format!("https://www.youtube.com/watch?v={video_id}"))
}

pub fn sanitize_filename(title: &str) -> String {
    let mut cleaned = String::with_capacity(title.len());
    let mut last_was_space = false;

    for ch in title.chars() {
        let forbidden = matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            || (ch as u32) < 0x20
            || ch as u32 == 0x7F;

        let mapped = if forbidden { ' ' } else { ch };
        if mapped.is_whitespace() {
            if !last_was_space {
                cleaned.push(' ');
                last_was_space = true;
            }
        } else {
            cleaned.push(mapped);
            last_was_space = false;
        }
    }

    let trimmed = cleaned.trim_matches([' ', '.']);
    let mut truncated = String::new();
    for ch in trimmed.chars().take(120) {
        truncated.push(ch);
    }
    let final_stem = truncated.trim_matches([' ', '.']);

    if final_stem.is_empty() {
        return "unduhin_media".to_string();
    }

    let upper = final_stem.to_ascii_uppercase();
    let base_token = upper.split('.').next().unwrap_or(&upper);
    if RESERVED_WINDOWS_NAMES.contains(&base_token) {
        format!("media_{final_stem}")
    } else {
        final_stem.to_string()
    }
}

pub fn resolve_unique_destination_with_allowed(
    downloads_dir: &Path,
    stem: &str,
    ext: &str,
    allowed_exts: &[&str],
) -> Result<PathBuf, String> {
    if !allowed_exts.contains(&ext) {
        return Err("Ekstensi output tidak diizinkan.".to_string());
    }

    let safe_stem = sanitize_filename(stem);
    for idx in 0..=9999u32 {
        let filename = if idx == 0 {
            format!("{safe_stem}.{ext}")
        } else {
            format!("{safe_stem} ({idx}).{ext}")
        };

        let rel = Path::new(&filename);
        if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err("Nama file output tidak aman.".to_string());
        }

        let candidate = downloads_dir.join(rel);
        if candidate.parent() != Some(downloads_dir) {
            return Err("Path output keluar dari folder Downloads.".to_string());
        }
        if !candidate.exists() {
            return Ok(candidate);
        }
    }

    Err("Terlalu banyak file dengan nama sama di folder Downloads.".to_string())
}

pub fn resolve_unique_destination(
    downloads_dir: &Path,
    stem: &str,
    ext: &str,
) -> Result<PathBuf, String> {
    resolve_unique_destination_with_allowed(downloads_dir, stem, ext, &["mp3", "mp4"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn accepts_valid_youtube_urls_and_canonicalizes() {
        assert_eq!(
            validate_youtube_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=12s").unwrap(),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert_eq!(
            validate_youtube_url("https://youtu.be/dQw4w9WgXcQ?si=abc").unwrap(),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert_eq!(
            validate_youtube_url("https://m.youtube.com/shorts/dQw4w9WgXcQ").unwrap(),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert_eq!(
            validate_youtube_url("https://music.youtube.com/watch?v=dQw4w9WgXcQ").unwrap(),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
    }

    #[test]
    fn rejects_insecure_non_youtube_playlist_and_live_urls() {
        assert!(validate_youtube_url("http://www.youtube.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(validate_youtube_url("https://evil.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(validate_youtube_url("https://127.0.0.1/watch?v=dQw4w9WgXcQ").is_err());
        assert!(validate_youtube_url("https://user@youtube.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(validate_youtube_url("https://youtube.com:8443/watch?v=dQw4w9WgXcQ").is_err());
        assert!(validate_youtube_url("https://youtube.com\\@evil/watch?v=dQw4w9WgXcQ").is_err());
        assert!(
            validate_youtube_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123").is_err()
        );
        assert!(validate_youtube_url("https://www.youtube.com/playlist?list=PL123").is_err());
        assert!(validate_youtube_url("https://www.youtube.com/live/dQw4w9WgXcQ").is_err());
    }

    #[test]
    fn sanitizes_traversal_and_windows_reserved_names() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "etc passwd");
        assert_eq!(sanitize_filename("CON"), "media_CON");
        assert_eq!(sanitize_filename("nul.txt"), "media_nul.txt");
        assert_eq!(sanitize_filename("com1"), "media_com1");
        assert_eq!(sanitize_filename("   ...  "), "unduhin_media");
        assert_eq!(sanitize_filename("Video: Demo <2026>?"), "Video Demo 2026");
    }

    #[test]
    fn resolves_unique_destination_without_overwrite() {
        let dir = std::env::temp_dir().join(format!("unduhin_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let first = resolve_unique_destination(&dir, "Lagu Bagus", "mp3").unwrap();
        assert_eq!(
            first.file_name().unwrap().to_str().unwrap(),
            "Lagu Bagus.mp3"
        );
        fs::write(&first, b"test").unwrap();

        let second = resolve_unique_destination(&dir, "Lagu Bagus", "mp3").unwrap();
        assert_eq!(
            second.file_name().unwrap().to_str().unwrap(),
            "Lagu Bagus (1).mp3"
        );

        assert!(resolve_unique_destination(&dir, "Lagu Bagus", "exe").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
