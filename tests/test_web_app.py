"""Security and integration tests for FastAPI Web Edition (B2)."""

from __future__ import annotations

import time
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

from unduhin.config import AdapterDownloadResult, MediaInfo, MediaMode
from unduhin.errors import PathSecurityError, ValidationError
from unduhin.web.app import create_app
from unduhin.web.jobs import JobStatus, resolve_safe_download_path
from unduhin.web.security import WebSecurityConfig


class FakeWebAdapter:
    """Offline fake MediaAdapter for Web Edition integration tests."""

    def extract_info(
        self,
        url: str,
        *,
        allow_playlist: bool = False,
        max_items: int = 50,
        verbose: bool = False,
    ) -> MediaInfo:
        return MediaInfo(
            id="vid123",
            title="<script>alert(1)</script> Demo",
            url=url,
            webpage_url=url,
            duration_seconds=30.0,
            filesize_approx=1024,
            extractor_key="Youtube",
        )

    def download(
        self,
        url: str,
        *,
        mode: MediaMode,
        audio_bitrate: int,
        max_height: int,
        staging_dir: Path,
        allow_playlist: bool = False,
        verbose: bool = False,
        progress_callback=None,
        cancel_check=None,
    ) -> AdapterDownloadResult:
        ext = ".mp3" if mode is MediaMode.AUDIO else ".mp4"
        out = staging_dir / f"vid123{ext}"
        out.write_bytes(b"ID3FAKEAUDIO")
        return AdapterDownloadResult(filepath=out, info=self.extract_info(url))


def _make_client(tmp_path: Path, **cfg_kwargs) -> tuple[TestClient, WebSecurityConfig]:
    cfg = WebSecurityConfig(port=8000, **cfg_kwargs)
    app = create_app(
        config=cfg,
        adapter=FakeWebAdapter(),
        work_root=tmp_path,
        resolve_dns=False,
        internet_check=lambda: True,
    )
    return TestClient(app, base_url="http://127.0.0.1:8000"), cfg


def _auth(client: TestClient, token: str) -> None:
    res = client.post(
        "/api/auth/session",
        json={"token": token},
        headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
    )
    assert res.status_code == 200


def test_security_headers_and_docs_disabled(tmp_path: Path) -> None:
    client, _ = _make_client(tmp_path)
    r = client.get("/")
    assert r.status_code == 200
    assert "frame-ancestors 'none'" in r.headers["Content-Security-Policy"]
    assert r.headers["X-Frame-Options"] == "DENY"
    assert r.headers["X-Content-Type-Options"] == "nosniff"
    assert r.headers["Referrer-Policy"] == "no-referrer"
    assert "access-control-allow-origin" not in {k.lower() for k in r.headers}

    for doc_path in ("/docs", "/redoc", "/openapi.json"):
        assert client.get(doc_path).status_code == 404


def test_host_allowlist_rejects_dns_rebinding_and_allows_single_ts(tmp_path: Path) -> None:
    client, _ = _make_client(tmp_path, tailscale_hostname="media-box.tail123.ts.net")
    assert client.get("/", headers={"Host": "evil.com"}).status_code == 400
    assert client.get("/", headers={"Host": "other.tail123.ts.net"}).status_code == 400
    assert client.get("/", headers={"Host": "media-box.tail123.ts.net"}).status_code == 200

    with pytest.raises(ValidationError):
        WebSecurityConfig(tailscale_hostname="*.tail123.ts.net")
    with pytest.raises(ValidationError):
        WebSecurityConfig(host=".".join(["0", "0", "0", "0"]))


def test_csrf_and_origin_enforcement(tmp_path: Path) -> None:
    client, cfg = _make_client(tmp_path)
    # Missing Origin
    r1 = client.post(
        "/api/auth/session",
        json={"token": cfg.session_token},
        headers={"X-Unduhin-CSRF": "1"},
    )
    assert r1.status_code == 403
    # Foreign Origin
    r2 = client.post(
        "/api/auth/session",
        json={"token": cfg.session_token},
        headers={"Origin": "https://evil.com", "X-Unduhin-CSRF": "1"},
    )
    assert r2.status_code == 403
    # Missing custom CSRF header
    r3 = client.post(
        "/api/auth/session",
        json={"token": cfg.session_token},
        headers={"Origin": "http://127.0.0.1:8000"},
    )
    assert r3.status_code == 403
    # text/plain Content-Type rejected
    r4 = client.post(
        "/api/auth/session",
        content='{"token":"dummy"}',
        headers={
            "Origin": "http://127.0.0.1:8000",
            "X-Unduhin-CSRF": "1",
            "Content-Type": "text/plain",
        },
    )
    assert r4.status_code == 403


def test_auth_required_lockout_and_revoke(tmp_path: Path) -> None:
    client, _ = _make_client(tmp_path)
    r = client.post(
        "/api/jobs",
        json={"url": "https://www.youtube.com/watch?v=abc", "format": "mp3"},
        headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
    )
    assert r.status_code == 401

    # 5 wrong attempts trigger global lockout 429
    for _ in range(4):
        bad = client.post(
            "/api/auth/session",
            json={"token": "wrong"},
            headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
        )
        assert bad.status_code == 401
    locked = client.post(
        "/api/auth/session",
        json={"token": "wrong"},
        headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
    )
    assert locked.status_code == 429


def test_revoke_invalidates_session_and_cookie_secure_flag(tmp_path: Path) -> None:
    client, cfg = _make_client(tmp_path, tailscale_hostname="media-box.tail123.ts.net")
    _auth(client, cfg.session_token)
    # Revoke invalidates existing session
    rev = client.post(
        "/api/auth/revoke",
        json={},
        headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
    )
    assert rev.status_code == 200
    assert (
        client.get("/api/jobs/00000000-0000-4000-8000-000000000000").status_code == 401
    )

    # HTTPS proxy sets Secure cookie
    https_res = client.post(
        "/api/auth/session",
        json={"token": client.app.state.config.session_token},  # type: ignore[attr-defined]
        headers={
            "Host": "media-box.tail123.ts.net",
            "Origin": "https://media-box.tail123.ts.net",
            "X-Unduhin-CSRF": "1",
            "X-Forwarded-Proto": "https",
        },
    )
    assert https_res.status_code == 200
    assert "secure" in https_res.headers["set-cookie"].lower()


def test_job_lifecycle_download_and_active_stream_ttl_guard(tmp_path: Path) -> None:
    client, cfg = _make_client(tmp_path)
    _auth(client, cfg.session_token)

    create_res = client.post(
        "/api/jobs",
        json={"url": "https://www.youtube.com/watch?v=vid123", "format": "mp3"},
        headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
    )
    assert create_res.status_code == 202
    job_id = create_res.json()["job_id"]

    # Wait briefly for single worker thread
    for _ in range(40):
        st = client.get(f"/api/jobs/{job_id}").json()
        if st["status"] == JobStatus.DONE.value:
            break
        time.sleep(0.05)
    assert st["status"] == JobStatus.DONE.value

    dl = client.get(f"/api/jobs/{job_id}/download")
    assert dl.status_code == 200
    assert dl.content == b"ID3FAKEAUDIO"
    assert dl.headers["X-Content-Type-Options"] == "nosniff"
    assert "attachment; filename=" in dl.headers["Content-Disposition"]

    # Active stream prevents TTL deletion
    jobs_mgr = client.app.state.jobs  # type: ignore[attr-defined]
    path, _ = jobs_mgr.acquire_stream(job_id)
    assert path.is_file()
    jobs_mgr._download_ttl = 0.0
    jobs_mgr.sweep_expired(now=time.monotonic() + 10.0)
    assert path.is_file()
    jobs_mgr.release_stream(job_id)
    jobs_mgr.sweep_expired(now=time.monotonic() + 10.0)
    assert not path.is_file()


def test_path_traversal_on_resolve_safe_download_path(tmp_path: Path) -> None:
    with pytest.raises(PathSecurityError):
        resolve_safe_download_path("../etc/passwd", tmp_path, ".mp3")
    with pytest.raises(PathSecurityError):
        resolve_safe_download_path("00000000-0000-4000-8000-000000000000", tmp_path, ".exe")
