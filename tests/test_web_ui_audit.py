"""Automated UI contrast, size budget, AU1 static security scan, and AU2/AU3 audit tests."""

from __future__ import annotations

import gzip
import re
import subprocess
import sys
from pathlib import Path

from fastapi.testclient import TestClient

from unduhin.web.app import create_app
from unduhin.web.security import WebSecurityConfig

STATIC_DIR = Path(__file__).resolve().parent.parent / "src" / "unduhin" / "web" / "static"


def _srgb_to_linear(c: int) -> float:
    s = c / 255.0
    return s / 12.92 if s <= 0.03928 else ((s + 0.055) / 1.055) ** 2.4


def _rel_luminance(rgb: tuple[int, int, int]) -> float:
    r, g, b = rgb
    return 0.2126 * _srgb_to_linear(r) + 0.7152 * _srgb_to_linear(g) + 0.0722 * _srgb_to_linear(b)


def _contrast_ratio(fg: tuple[int, int, int], bg: tuple[int, int, int]) -> float:
    l1 = _rel_luminance(fg)
    l2 = _rel_luminance(bg)
    hi, lo = max(l1, l2), min(l1, l2)
    return (hi + 0.05) / (lo + 0.05)


def _blend(fg: tuple[int, int, int], alpha: float, bg: tuple[int, int, int]) -> tuple[int, int, int]:
    return (
        round(fg[0] * alpha + bg[0] * (1.0 - alpha)),
        round(fg[1] * alpha + bg[1] * (1.0 - alpha)),
        round(fg[2] * alpha + bg[2] * (1.0 - alpha)),
    )


def test_wcag_aa_contrast_on_worst_case_glass_surfaces() -> None:
    # Light mode worst-case glass: rgba(255,255,255, 0.78) over #DCE6E3 tinted mesh
    light_glass = _blend((255, 255, 255), 0.78, (220, 230, 227))
    assert _contrast_ratio((20, 26, 24), light_glass) >= 4.5  # --text #141A18
    assert _contrast_ratio((70, 82, 78), light_glass) >= 4.5  # --text-muted #46524E
    assert _contrast_ratio((82, 94, 90), (255, 255, 255)) >= 4.5  # --placeholder #525E5A
    assert _contrast_ratio((70, 82, 78), (226, 234, 231)) >= 4.5  # inactive tab on --seg-bg
    assert _contrast_ratio((255, 255, 255), (15, 107, 92)) >= 4.5  # --accent #0F6B5C
    assert _contrast_ratio((255, 255, 255), (180, 35, 24)) >= 4.5  # --err #B42318
    # Light status pills
    assert _contrast_ratio((17, 107, 62), (229, 245, 236)) >= 4.5  # ok
    assert _contrast_ratio((133, 77, 0), (255, 243, 220)) >= 4.5  # warn
    assert _contrast_ratio((180, 35, 24), (254, 236, 236)) >= 4.5  # err
    assert _contrast_ratio((70, 82, 78), (230, 236, 234)) >= 4.5  # muted

    # Dark mode worst-case glass: rgba(21,31,28, 0.78) over #192A26 tinted mesh
    dark_glass = _blend((21, 31, 28), 0.78, (25, 42, 38))
    assert _contrast_ratio((240, 245, 243), dark_glass) >= 4.5  # --text #F0F5F3
    assert _contrast_ratio((169, 184, 179), dark_glass) >= 4.5  # --text-muted #A9B8B3
    assert _contrast_ratio((153, 169, 164), (21, 31, 28)) >= 4.5  # --placeholder #99A9A4
    assert _contrast_ratio((169, 184, 179), (29, 41, 37)) >= 4.5  # inactive tab on --seg-bg
    assert _contrast_ratio((255, 255, 255), (24, 122, 104)) >= 4.5  # --accent #187A68
    # Dark status pills
    assert _contrast_ratio((52, 211, 153), (13, 41, 30)) >= 4.5  # ok
    assert _contrast_ratio((251, 191, 36), (42, 31, 10)) >= 4.5  # warn
    assert _contrast_ratio((248, 113, 113), (50, 21, 21)) >= 4.5  # err
    assert _contrast_ratio((169, 184, 179), (30, 40, 37)) >= 4.5  # muted


def test_ui_asset_size_budgets_and_blur_count() -> None:
    files = [f for f in STATIC_DIR.iterdir() if f.is_file()]
    gz_sizes = {f.name: len(gzip.compress(f.read_bytes())) for f in files}
    total_gz = sum(gz_sizes.values())
    assert total_gz <= 60 * 1024, f"Total gzip {total_gz} exceeds 60 KB"
    assert gz_sizes["style.css"] <= 15 * 1024, f"CSS gzip {gz_sizes['style.css']} exceeds 15 KB"
    assert gz_sizes["app.js"] <= 30 * 1024, f"JS gzip {gz_sizes['app.js']} exceeds 30 KB"

    html = (STATIC_DIR / "index.html").read_text(encoding="utf-8")
    assert html.count("glass-surface") <= 3


def test_au1_forbidden_patterns_absent_in_static_assets() -> None:
    html = (STATIC_DIR / "index.html").read_text(encoding="utf-8")
    assert not re.search(r"\son[a-z]+\s*=", html, re.IGNORECASE)
    assert not re.search(r"\sstyle\s*=", html, re.IGNORECASE)
    assert "<style" not in html.lower()
    assert not re.search(r"<script(?![^>]*\bsrc=)", html, re.IGNORECASE)

    for path in STATIC_DIR.iterdir():
        if not path.is_file():
            continue
        content = path.read_text(encoding="utf-8")
        if path.name != "icon.svg":
            ext_urls = re.findall(r"https?://[a-z0-9-]+\.[a-z0-9.-]+", content, re.IGNORECASE)
            assert all(u.lower() == "https://www.youtube.com" for u in ext_urls), (
                f"External URLs found in {path.name}: {ext_urls}"
            )
        else:
            assert "http://www.w3.org/2000/svg" in content
        for forbidden in (
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "document.write",
            "eval(",
            "new Function",
            "javascript:",
        ):
            assert forbidden not in content, f"{forbidden} found in {path.name}"

    js = (STATIC_DIR / "app.js").read_text(encoding="utf-8")
    assert "sessionStorage" not in js
    assert js.count("localStorage.setItem") == 1
    pref_writes = re.findall(r'safePrefSet\("([^"]+)",', js)
    allowed_keys = {"unduhin_lang", "unduhin_theme", "unduhin_glass"}
    assert set(pref_writes) == allowed_keys


def test_r2b_binary_glass_switch_and_no_legacy_effect_tokens() -> None:
    css = (STATIC_DIR / "style.css").read_text(encoding="utf-8")
    html = (STATIC_DIR / "index.html").read_text(encoding="utf-8")
    js = (STATIC_DIR / "app.js").read_text(encoding="utf-8")

    # Every backdrop-filter must be scoped under @supports + :root[data-glass="on"] .glass-surface
    bf_lines = [line.strip() for line in css.splitlines() if "backdrop-filter" in line]
    assert len(bf_lines) == 3
    assert bf_lines[0].startswith("@supports")
    assert bf_lines[1].startswith("-webkit-backdrop-filter:")
    assert bf_lines[2].startswith("backdrop-filter:")
    assert ':root[data-glass="on"] .glass-surface' in css

    assert 'role="switch"' in html
    assert 'data-glass="on"' in html

    for legacy in ("data-effect", "eff-off", "eff-soft", "eff-full", "lembut", ">penuh<", '"penuh"'):
        assert legacy not in css.lower(), f"legacy {legacy} in style.css"
        assert legacy not in html.lower(), f"legacy {legacy} in index.html"
        assert legacy not in js.lower(), f"legacy {legacy} in app.js"


def test_au2_csp_and_policy_regression(tmp_path: Path) -> None:
    cfg = WebSecurityConfig(port=8000)
    app = create_app(config=cfg, work_root=tmp_path, resolve_dns=False, internet_check=lambda: True)
    client = TestClient(app, base_url="http://127.0.0.1:8000")

    res = client.get("/")
    csp = res.headers["Content-Security-Policy"]
    assert "unsafe-inline" not in csp
    assert "unsafe-eval" not in csp
    assert "frame-ancestors 'none'" in csp
    assert res.headers["X-Frame-Options"] == "DENY"
    assert res.headers["X-Content-Type-Options"] == "nosniff"
    assert "access-control-allow-origin" not in {k.lower() for k in res.headers}
    assert client.get("/docs").status_code == 404
    assert client.get("/openapi.json").status_code == 404
    assert client.get("/api/jobs").status_code == 401
    assert client.get("/api/system").status_code == 401

    auth = client.post(
        "/api/auth/session",
        json={"token": cfg.session_token},
        headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
    )
    assert auth.status_code == 200
    assert client.get("/api/jobs").json() == {"jobs": []}
    sys_res = client.get("/api/system")
    assert sys_res.status_code == 200
    assert set(sys_res.json().keys()) == {"ffmpeg", "deno", "ytdlp", "mode"}


def test_au3_web_edition_does_not_import_gradio() -> None:
    proc = subprocess.run(
        [
            sys.executable,
            "-c",
            "import sys, unduhin.web.app; assert 'gradio' not in sys.modules",
        ],
        shell=False,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
