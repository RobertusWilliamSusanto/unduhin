"""Tests for R3 static portfolio demo isolation and build_demo.py."""

from __future__ import annotations

import importlib.util
import json
import re
from pathlib import Path

from fastapi.testclient import TestClient

from unduhin.web.app import create_app
from unduhin.web.security import WebSecurityConfig

REPO_ROOT = Path(__file__).resolve().parent.parent


def test_production_never_loads_or_serves_demo() -> None:
    prod_html = (REPO_ROOT / "src" / "unduhin" / "web" / "static" / "index.html").read_text(
        encoding="utf-8"
    )
    assert "mock-api" not in prod_html
    assert "demo.html" not in prod_html

    cfg = WebSecurityConfig(port=8000)
    app = create_app(config=cfg, resolve_dns=False, internet_check=lambda: True)
    client = TestClient(app, base_url="http://127.0.0.1:8000")
    assert client.get("/static/mock-api.js").status_code == 404
    assert client.get("/demo.html").status_code == 404


def test_build_demo_generates_safe_bundle(tmp_path: Path) -> None:
    spec = importlib.util.spec_from_file_location(
        "build_demo", REPO_ROOT / "scripts" / "build_demo.py"
    )
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)

    out_dir = tmp_path / "dist-demo"
    stats = mod.build_demo(REPO_ROOT, out_dir)
    assert stats["gz_bytes"] <= 30 * 1024

    vercel_cfg = json.loads((out_dir / "vercel.json").read_text(encoding="utf-8"))
    hdrs = {h["key"]: h["value"] for h in vercel_cfg["headers"][0]["headers"]}
    assert "unsafe-inline" not in hdrs["Content-Security-Policy"]
    assert hdrs["X-Frame-Options"] == "DENY"

    demo_html = (out_dir / "index.html").read_text(encoding="utf-8")
    assert "DEMO: simulasi, tanpa unduhan nyata" in demo_html
    assert not re.search(r"\sstyle\s*=", demo_html, re.IGNORECASE)
    assert not re.search(r"\son[a-z]+\s*=", demo_html, re.IGNORECASE)

    mock_js = (out_dir / "mock-api.js").read_text(encoding="utf-8")
    assert "fetch(" not in mock_js
    assert "innerHTML" not in mock_js
    assert "eval(" not in mock_js
