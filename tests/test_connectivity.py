"""Tests for R1 ConnectivityMonitor, /api/status, and JS status reducer."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

from fastapi.testclient import TestClient

from unduhin.web.app import create_app
from unduhin.web.connectivity import ConnectivityMonitor
from unduhin.web.security import WebSecurityConfig


def test_connectivity_monitor_hysteresis_cache_and_active_gate() -> None:
    now = 100.0
    results = [True, False, False, True]
    calls = 0

    def fake_probe() -> bool:
        nonlocal calls
        val = results[min(calls, len(results) - 1)]
        calls += 1
        return val

    mon = ConnectivityMonitor(probe=fake_probe, clock=lambda: now, cache_ttl_seconds=5.0)
    # No active client yet -> does not probe
    assert mon.get_status().internet == "unknown"
    assert calls == 0

    mon.record_client_activity()
    assert mon.get_status().internet == "up"
    assert calls == 1

    # Within 5s cache -> no new probe
    now += 2.0
    assert mon.get_status().internet == "up"
    assert calls == 1

    # 1st failure -> hysteresis keeps "up"
    now += 6.0
    assert mon.get_status().internet == "up"
    assert calls == 2

    # 2nd consecutive failure -> "down"
    now += 6.0
    assert mon.get_status().internet == "down"
    assert calls == 3

    # 1st success -> recovers immediately to "up"
    now += 6.0
    assert mon.get_status().internet == "up"
    assert calls == 4


def test_api_status_requires_session_no_store_and_rate_limit(tmp_path: Path) -> None:
    cfg = WebSecurityConfig(port=8000)
    now = 10.0
    mon = ConnectivityMonitor(probe=lambda: False, clock=lambda: now, cache_ttl_seconds=5.0)
    app = create_app(
        config=cfg,
        work_root=tmp_path,
        resolve_dns=False,
        internet_check=lambda: False,
        connectivity_monitor=mon,
    )
    client = TestClient(app, base_url="http://127.0.0.1:8000")

    # Unauthenticated -> 401
    assert client.get("/api/status").status_code == 401

    # Authenticate
    res = client.post(
        "/api/auth/session",
        json={"token": cfg.session_token},
        headers={"Origin": "http://127.0.0.1:8000", "X-Unduhin-CSRF": "1"},
    )
    assert res.status_code == 200

    # 2 cycles -> down
    r1 = client.get("/api/status")
    assert r1.status_code == 200
    assert r1.headers["Cache-Control"] == "no-store"
    assert set(r1.json().keys()) == {"engine", "internet", "checked_at", "ffmpeg"}

    now += 6.0
    r2 = client.get("/api/status")
    assert r2.json()["internet"] == "down"

    # Rate limit triggers 429 after 30 requests
    for _ in range(28):
        assert client.get("/api/status").status_code == 200
    assert client.get("/api/status").status_code == 429


def test_js_status_reducer_with_node_if_available() -> None:
    node = shutil.which("node")
    assert node is not None, "node is expected in dev environment"
    status_js = (
        Path(__file__).resolve().parent.parent
        / "src"
        / "unduhin"
        / "web"
        / "static"
        / "status.js"
    )
    script = (
        f"const s = require({str(status_js)!r});"
        "const assert = require('assert');"
        "assert.strictEqual(s.reduceStatus({authExpired:true,deviceOnline:true}).kind,'session_expired');"
        "assert.strictEqual(s.reduceStatus({deviceOnline:false,isLocalHost:true}).kind,'offline');"
        "assert.strictEqual(s.reduceStatus({deviceOnline:true,consecutiveFetchFails:2,isLocalHost:false}).kind,'host_unreachable');"
        "assert.strictEqual(s.reduceStatus({deviceOnline:true,serverInternet:'down',isLocalHost:false}).kind,'internet_down');"
        "assert.strictEqual(s.reduceStatus({deviceOnline:true,serverInternet:'up'}).kind,'online');"
        "assert.strictEqual(s.nextPollDelayMs(0),5000);"
        "assert.strictEqual(s.nextPollDelayMs(10),15000);"
        "assert.strictEqual(s.canSwitchDisplay(1000,2600,1500),true);"
        "assert.strictEqual(s.canSwitchDisplay(1000,2000,1500),false);"
        "assert.strictEqual(s.normalizeGlassPref('off'),'off');"
        "assert.strictEqual(s.normalizeGlassPref('on'),'on');"
        "assert.strictEqual(s.normalizeGlassPref('<script>'),'on');"
        "assert.strictEqual(s.migrateLegacyEffect('lembut'),'on');"
        "assert.strictEqual(s.migrateLegacyEffect('penuh'),'on');"
        "assert.strictEqual(s.migrateLegacyEffect('mati'),'off');"
        "assert.strictEqual(s.migrateLegacyEffect('invalid'),null);"
    )
    proc = subprocess.run(  # noqa: S603  # justified: constant test script with shell=False
        [node, "-e", script],
        shell=False,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
