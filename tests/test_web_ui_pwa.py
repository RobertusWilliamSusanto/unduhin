"""Tests for B3 static mobile-first UI & PWA security rules."""

from __future__ import annotations

import re
from pathlib import Path

from fastapi.testclient import TestClient

from unduhin.web.app import create_app
from unduhin.web.security import WebSecurityConfig

STATIC_DIR = Path(__file__).resolve().parent.parent / "src" / "unduhin" / "web" / "static"


def test_static_ui_has_no_inline_scripts_styles_or_external_assets() -> None:
    html = (STATIC_DIR / "index.html").read_text(encoding="utf-8")
    assert "<style" not in html.lower()
    assert not re.search(r"<script(?![^>]*\bsrc=)", html, re.IGNORECASE)
    assert "http://" not in html.lower()
    assert "https://fonts" not in html.lower()
    assert "cdn" not in html.lower()

    js = (STATIC_DIR / "app.js").read_text(encoding="utf-8")
    assert "innerHTML" not in js
    assert "outerHTML" not in js
    assert "document.write" not in js
    assert "textContent" in js
    assert "navigator.share" in js


def test_service_worker_never_caches_api_and_has_kill_switch() -> None:
    sw = (STATIC_DIR / "sw.js").read_text(encoding="utf-8")
    assert 'url.pathname.startsWith("/api/")' in sw
    assert "KILL_SWITCH" in sw
    assert "unregister()" in sw


def test_pwa_routes_served_same_origin_with_security_headers(tmp_path: Path) -> None:
    cfg = WebSecurityConfig(port=8000)
    app = create_app(
        config=cfg,
        work_root=tmp_path,
        resolve_dns=False,
        internet_check=lambda: True,
    )
    client = TestClient(app, base_url="http://127.0.0.1:8000")

    for route in ("/", "/manifest.json", "/sw.js", "/static/style.css", "/static/app.js", "/static/icon.svg"):
        res = client.get(route)
        assert res.status_code == 200, route
        assert "Content-Security-Policy" in res.headers
        assert res.headers["X-Frame-Options"] == "DENY"
        assert res.headers["X-Content-Type-Options"] == "nosniff"
