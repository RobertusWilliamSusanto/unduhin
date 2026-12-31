use std::time::Duration;

use reqwest::header::LOCATION;
use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode};
use serde::Serialize;
use url::Url;

pub const RELEASES_LATEST_URL: &str =
    "https://github.com/RobertusWilliamSusanto/unduhin/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/RobertusWilliamSusanto/unduhin/releases";
pub const ALLOWED_RELEASE_PREFIX: &str =
    "https://github.com/RobertusWilliamSusanto/unduhin/releases/";
const UPDATE_TIMEOUT_SECS: u64 = 10;

#[derive(Clone, Debug, Serialize)]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
}

pub fn parse_semver(raw: &str) -> Result<(u64, u64, u64), String> {
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);

    let mut parts = without_v.split('.');
    let major_s = parts
        .next()
        .ok_or_else(|| format!("Versi '{raw}' tidak valid."))?;
    let minor_s = parts
        .next()
        .ok_or_else(|| format!("Versi '{raw}' tidak valid."))?;
    let patch_s = parts
        .next()
        .ok_or_else(|| format!("Versi '{raw}' tidak valid."))?;
    if parts.next().is_some() {
        return Err(format!("Versi '{raw}' harus berformat major.minor.patch."));
    }

    let parse_part = |s: &str| -> Result<u64, String> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("Komponen versi '{s}' tidak valid."));
        }
        s.parse::<u64>()
            .map_err(|_| format!("Angka versi '{s}' terlalu besar."))
    };

    Ok((
        parse_part(major_s)?,
        parse_part(minor_s)?,
        parse_part(patch_s)?,
    ))
}

pub fn validate_release_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL rilis tidak boleh kosong.".to_string());
    }
    if trimmed.contains('\\')
        || trimmed.chars().any(|c| {
            !c.is_ascii_graphic() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '{' | '}' | '|')
        })
    {
        return Err("URL rilis mengandung karakter tidak diizinkan.".to_string());
    }

    let parsed = Url::parse(trimmed).map_err(|_| "Format URL rilis tidak valid.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("URL rilis wajib menggunakan https://.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL rilis tidak boleh mengandung kredensial.".to_string());
    }
    if parsed.port().is_some() {
        return Err("URL rilis tidak boleh menggunakan port kustom.".to_string());
    }

    let normalized = parsed.as_str();
    if normalized != RELEASES_PAGE_URL && !normalized.starts_with(ALLOWED_RELEASE_PREFIX) {
        return Err("URL rilis harus berasal dari repositori resmi unduhin di GitHub.".to_string());
    }
    Ok(normalized.to_string())
}

pub fn extract_tag_from_location(location: &str) -> Result<Option<(String, String)>, String> {
    let trimmed = location.trim();
    let absolute = if trimmed.starts_with('/') {
        format!("https://github.com{trimmed}")
    } else {
        trimmed.to_string()
    };

    let clean_url = validate_release_url(&absolute)?;
    let parsed =
        Url::parse(&clean_url).map_err(|_| "Format URL redirect tidak valid.".to_string())?;
    let path = parsed.path();

    let Some(after_tag) = path.strip_prefix("/RobertusWilliamSusanto/unduhin/releases/tag/") else {
        return Ok(None);
    };

    let tag = after_tag.split('/').next().unwrap_or("").trim();
    if tag.is_empty() {
        return Ok(None);
    }

    let (maj, min, pat) = parse_semver(tag)?;
    let canonical_version = format!("{maj}.{min}.{pat}");
    Ok(Some((canonical_version, clean_url)))
}

fn build_no_redirect_client() -> Result<Client, String> {
    Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(UPDATE_TIMEOUT_SECS))
        .user_agent(concat!("unduhin/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("Gagal menyiapkan HTTP client: {e}"))
}

fn map_network_error() -> String {
    "Gagal mengecek update (offline atau koneksi timeout).".to_string()
}

pub async fn run_check_app_update() -> Result<AppUpdateInfo, String> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let current_semver = parse_semver(&current_version)?;
    let client = build_no_redirect_client()?;

    let mut resp = client
        .head(RELEASES_LATEST_URL)
        .send()
        .await
        .map_err(|_| map_network_error())?;

    if resp.status() == StatusCode::METHOD_NOT_ALLOWED
        || (resp.status().is_redirection() && !resp.headers().contains_key(LOCATION))
    {
        resp = client
            .get(RELEASES_LATEST_URL)
            .send()
            .await
            .map_err(|_| map_network_error())?;
    }

    if resp.status().is_redirection() {
        if let Some(loc_val) = resp.headers().get(LOCATION) {
            let loc_str = loc_val
                .to_str()
                .map_err(|_| "Header redirect rilis tidak valid.".to_string())?;
            if let Some((latest_version, release_url)) = extract_tag_from_location(loc_str)? {
                let latest_semver = parse_semver(&latest_version)?;
                return Ok(AppUpdateInfo {
                    current_version,
                    latest_version,
                    has_update: latest_semver > current_semver,
                    release_url,
                });
            }
        }
        return Ok(AppUpdateInfo {
            current_version: current_version.clone(),
            latest_version: current_version,
            has_update: false,
            release_url: RELEASES_PAGE_URL.to_string(),
        });
    }

    if resp.status() == StatusCode::OK || resp.status() == StatusCode::NOT_FOUND {
        return Ok(AppUpdateInfo {
            current_version: current_version.clone(),
            latest_version: current_version,
            has_update: false,
            release_url: RELEASES_PAGE_URL.to_string(),
        });
    }

    Err(format!(
        "Gagal mengecek update (HTTP {}).",
        resp.status().as_u16()
    ))
}

pub fn run_open_release_url(url: String) -> Result<(), String> {
    let clean_url = validate_release_url(&url)?;
    if clean_url != RELEASES_PAGE_URL && !clean_url.starts_with(ALLOWED_RELEASE_PREFIX) {
        return Err("URL rilis ditolak.".to_string());
    }

    open_url_in_default_browser(&clean_url)
}

#[cfg(windows)]
fn open_url_in_default_browser(clean_url: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let open_verb: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let url_wide: Vec<u16> = OsStr::new(clean_url).encode_wide().chain(Some(0)).collect();

    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            open_verb.as_ptr(),
            url_wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (code as isize) <= 32 {
        return Err("Gagal membuka tautan rilis di browser default.".to_string());
    }
    Ok(())
}

#[cfg(not(windows))]
fn open_url_in_default_browser(clean_url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(target_os = "macos"))]
    let opener = "xdg-open";

    std::process::Command::new(opener)
        .arg("--")
        .arg(clean_url)
        .spawn()
        .map_err(|e| format!("Gagal membuka browser default: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_semver_versions() {
        let old = parse_semver("0.2.0").unwrap();
        let newer = parse_semver("0.3.0").unwrap();
        assert!(newer > old);
        assert_eq!(parse_semver("v1.0.0").unwrap(), (1, 0, 0));
        assert_eq!(parse_semver(" V2.10.3 ").unwrap(), (2, 10, 3));

        assert!(parse_semver("1.0").is_err());
        assert!(parse_semver("1.2.3.4").is_err());
        assert!(parse_semver("v1.2.beta").is_err());
        assert!(parse_semver("abc").is_err());
        assert!(parse_semver("").is_err());
    }

    #[test]
    fn validates_release_url_strictly() {
        let ok = "https://github.com/RobertusWilliamSusanto/unduhin/releases/tag/v0.3.0";
        assert_eq!(validate_release_url(ok).unwrap(), ok);
        assert_eq!(
            validate_release_url(RELEASES_PAGE_URL).unwrap(),
            RELEASES_PAGE_URL
        );

        assert!(validate_release_url("https://evil.com/releases/tag/v0.3.0").is_err());
        assert!(validate_release_url(
            "http://github.com/RobertusWilliamSusanto/unduhin/releases/tag/v0.3.0"
        )
        .is_err());
        assert!(validate_release_url("javascript:alert(1)").is_err());
        assert!(validate_release_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_release_url(
            "https://github.com/RobertusWilliamSusanto/unduhin/releases/../../other/repo"
        )
        .is_err());
        assert!(validate_release_url(
            "https://user:pass@github.com/RobertusWilliamSusanto/unduhin/releases/tag/v0.3.0"
        )
        .is_err());
    }

    #[test]
    fn extracts_tag_or_returns_none_without_tag_segment() {
        let tag = extract_tag_from_location(
            "https://github.com/RobertusWilliamSusanto/unduhin/releases/tag/v0.3.0",
        )
        .unwrap()
        .unwrap();
        assert_eq!(tag.0, "0.3.0");

        let rel = extract_tag_from_location("/RobertusWilliamSusanto/unduhin/releases/tag/v1.2.0")
            .unwrap()
            .unwrap();
        assert_eq!(rel.0, "1.2.0");

        assert!(extract_tag_from_location(
            "https://github.com/RobertusWilliamSusanto/unduhin/releases"
        )
        .unwrap()
        .is_none());
    }
}
