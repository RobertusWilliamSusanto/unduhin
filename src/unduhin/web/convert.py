"""Offline L2 local media conversion helpers: magic-byte validation & hardened FFmpeg."""

from __future__ import annotations

import subprocess
from collections.abc import Callable
from pathlib import Path

from unduhin.config import WEB_CONVERT_TIMEOUT_SECONDS, MediaMode
from unduhin.errors import DependencyError, DownloadFailedError, ValidationError

ALLOWED_INPUT_EXTENSIONS: frozenset[str] = frozenset(
    {".mp4", ".mkv", ".webm", ".mov", ".mp3", ".wav", ".m4a", ".ogg", ".flac"}
)


def validate_upload_extension(filename: str) -> str:
    """Validate single allowed media extension; reject double extensions or playlists."""
    name = Path(filename).name.strip()
    if not name or name.startswith("."):
        raise ValidationError("error.invalid_option", detail="filename")
    suffixes = [s.lower() for s in Path(name).suffixes]
    if len(suffixes) != 1 or suffixes[0] not in ALLOWED_INPUT_EXTENSIONS:
        raise ValidationError("error.invalid_option", detail="extension")
    return suffixes[0]


def detect_demuxer_from_magic_bytes(header: bytes) -> str:
    """Identify an explicit FFmpeg demuxer from magic bytes; reject text/playlists/unknown."""
    if len(header) < 12:
        raise ValidationError("error.invalid_option", detail="magic_bytes")

    upper_head = header[:32].lstrip().upper()
    if upper_head.startswith((b"#EXTM3U", b"FFCONCAT", b"<HTML", b"<!DOCTYPE", b"<?XML")):
        raise ValidationError("error.invalid_option", detail="playlist_or_text_rejected")

    if header[4:8] == b"ftyp":
        return "mov,mp4,m4a,3gp,3g2,mj2"
    if header.startswith(b"\x1a\x45\xdf\xa3"):
        return "matroska,webm"
    if header.startswith(b"ID3") or (header[0] == 0xFF and (header[1] & 0xE0) == 0xE0):
        return "mp3"
    if header.startswith(b"RIFF") and header[8:12] == b"WAVE":
        return "wav"
    if header.startswith(b"OggS"):
        return "ogg"
    if header.startswith(b"fLaC"):
        return "flac"

    raise ValidationError("error.invalid_option", detail="magic_bytes")


def build_hardened_ffmpeg_cmd(
    *,
    ffmpeg_bin: str,
    demuxer: str,
    input_path: Path,
    output_path: Path,
    mode: MediaMode,
) -> list[str]:
    """Build a hardened FFmpeg argument list (AUD-04) with no shell and strict protocol whitelist."""
    cmd = [
        ffmpeg_bin,
        "-nostdin",
        "-y",
        "-protocol_whitelist",
        "file,pipe",
        "-f",
        demuxer,
        "-i",
        str(input_path),
    ]
    if mode is MediaMode.AUDIO:
        cmd.extend(["-vn", "-c:a", "libmp3lame", "-b:a", "192k", str(output_path)])
    else:
        cmd.extend(
            ["-c:v", "libx264", "-c:a", "aac", "-movflags", "+faststart", str(output_path)]
        )
    return cmd


FfmpegRunner = Callable[[list[str], int], None]


def default_ffmpeg_runner(cmd: list[str], timeout_seconds: int) -> None:
    """Execute FFmpeg safely with ``shell=False`` and strict timeout."""
    try:
        proc = subprocess.run(  # noqa: S603
            cmd,
            shell=False,
            capture_output=True,
            timeout=timeout_seconds,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise DownloadFailedError("error.unexpected", detail="ffmpeg_timeout") from exc
    except OSError as exc:
        raise DependencyError("error.ffmpeg_missing") from exc

    if proc.returncode != 0:
        raise DownloadFailedError("error.unexpected", detail="ffmpeg_failed")


def run_hardened_conversion(
    *,
    ffmpeg_bin: str | None,
    demuxer: str,
    input_path: Path,
    output_path: Path,
    mode: MediaMode,
    timeout_seconds: int = WEB_CONVERT_TIMEOUT_SECONDS,
    runner: FfmpegRunner | None = None,
) -> None:
    """Validate FFmpeg availability and run hardened conversion inside staging."""
    if not ffmpeg_bin:
        raise DependencyError("error.ffmpeg_missing")
    cmd = build_hardened_ffmpeg_cmd(
        ffmpeg_bin=ffmpeg_bin,
        demuxer=demuxer,
        input_path=input_path,
        output_path=output_path,
        mode=mode,
    )
    (runner or default_ffmpeg_runner)(cmd, timeout_seconds)
