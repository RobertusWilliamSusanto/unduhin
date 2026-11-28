"""Tests for Offline L1/L2 mode: internet_reachable, /api/convert, magic bytes, FFmpeg hardening."""

from __future__ import annotations

import time
from pathlib import Path

from fastapi.testclient import TestClient

from unduhin.web.app import create_app
from unduhin.web.convert import build_hardened_ffmpeg_cmd
from unduhin.web.jobs import JobStatus
from unduhin.web.security import WebSecurityConfig


def _client(
    tmp_path: Path,
    *,
    internet_ok: bool = True,
    max_upload_bytes: int = 1024 * 1024,
    ffmpeg_runner=None,
) -> tuple[TestClient, WebSecurityConfig]:
    cfg = WebSecurityConfig(port=8000, max_upload_bytes=max_upload_bytes)
    app = create_app(
        config=cfg,
        work_root=tmp_path,
        resolve_dns=False,
        internet_check=lambda: internet_ok,
        ffmpeg_runner=ffmpeg_runner,
    )
    client = TestClient(app, base_url="http://127.0.0.1:8000")
    res = client.post(
        "/api/auth/session",
        json={"token": cfg.session_token},
        headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
    )
    assert res.status_code == 200
    return client, cfg


def test_offline_l1_blocks_youtube_download_and_reports_health(tmp_path: Path) -> None:
    client, _ = _client(tmp_path, internet_ok=False)
    h = client.get("/api/health")
    assert h.json()["internet_reachable"] is False

    r = client.post(
        "/api/jobs",
        json={"url": "https://www.youtube.com/watch?v=abc", "format": "mp3"},
        headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
    )
    assert r.status_code == 503
    assert r.json()["detail"]["code"] == "NETWORK_OFFLINE"


def test_convert_rejects_oversized_bad_magic_double_ext_and_playlist(tmp_path: Path) -> None:
    client, _ = _client(tmp_path, max_upload_bytes=64)
    headers = {"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"}

    # Oversized streaming upload -> 413
    big = client.post(
        "/api/convert",
        headers=headers,
        data={"format": "mp3"},
        files={"file": ("video.mp4", b"\x00\x00\x00\x18ftypmp42" + b"A" * 100, "video/mp4")},
    )
    assert big.status_code == 413

    # Double extension -> 400
    dbl = client.post(
        "/api/convert",
        headers=headers,
        data={"format": "mp3"},
        files={"file": ("evil.mp4.exe", b"\x00\x00\x00\x18ftypmp42aaaa", "application/octet-stream")},
    )
    assert dbl.status_code == 400

    # Playlist disguised as mp4 -> 400
    m3u = client.post(
        "/api/convert",
        headers=headers,
        data={"format": "mp3"},
        files={"file": ("list.mp4", b"#EXTM3U\nhttp://127.0.0.1/secret", "video/mp4")},
    )
    assert m3u.status_code == 400

    # Bad magic bytes -> 400
    bad = client.post(
        "/api/convert",
        headers=headers,
        data={"format": "mp3"},
        files={"file": ("fake.mp4", b"MZ\x90\x00PE\x00\x00not_a_video", "video/mp4")},
    )
    assert bad.status_code == 400


def test_convert_success_with_hardened_ffmpeg_runner(tmp_path: Path, monkeypatch) -> None:
    captured_cmds: list[list[str]] = []

    def fake_runner(cmd: list[str], timeout_s: int) -> None:
        captured_cmds.append(cmd)
        Path(cmd[-1]).write_bytes(b"ID3CONVERTED")

    monkeypatch.setattr("unduhin.web.jobs.find_ffmpeg", lambda: "ffmpeg")
    client, _ = _client(tmp_path, ffmpeg_runner=fake_runner)
    headers = {"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"}

    res = client.post(
        "/api/convert",
        headers=headers,
        data={"format": "mp3"},
        files={"file": ("clip.mp4", b"\x00\x00\x00\x18ftypmp42" + b"\x00" * 32, "video/mp4")},
    )
    assert res.status_code == 202
    job_id = res.json()["job_id"]

    for _ in range(40):
        st = client.get(f"/api/jobs/{job_id}").json()
        if st["status"] == JobStatus.DONE.value:
            break
        time.sleep(0.05)
    assert st["status"] == JobStatus.DONE.value
    assert captured_cmds
    cmd = captured_cmds[0]
    assert "-nostdin" in cmd
    assert "-protocol_whitelist" in cmd
    assert "file,pipe" in cmd
    assert "-f" in cmd
    assert "mov,mp4,m4a,3gp,3g2,mj2" in cmd


def test_build_hardened_ffmpeg_cmd_flags() -> None:
    from unduhin.config import MediaMode

    cmd = build_hardened_ffmpeg_cmd(
        ffmpeg_bin="ffmpeg",
        demuxer="mp3",
        input_path=Path("in.mp3"),
        output_path=Path("out.mp4"),
        mode=MediaMode.VIDEO,
    )
    assert cmd[0] == "ffmpeg"
    assert "-nostdin" in cmd
    assert "-protocol_whitelist" in cmd
    assert "file,pipe" in cmd
