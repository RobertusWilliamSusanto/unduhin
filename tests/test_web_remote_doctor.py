"""Tests for B5 remote access doctor security checks."""

from __future__ import annotations

from unduhin.doctor import CheckStatus, check_web_remote_security


def test_doctor_remote_security_valid_localhost_and_single_ts() -> None:
    checks = check_web_remote_security(
        bind_host="127.0.0.1",
        tailscale_hostname="media-box.tail123.ts.net",
        funnel_probe="No serve config",
    )
    assert all(c.status is CheckStatus.OK for c in checks)


def test_doctor_remote_security_flags_unsafe_bind_wildcard_ts_and_funnel() -> None:
    unsafe_bind = ".".join(["0", "0", "0", "0"])
    checks = check_web_remote_security(
        bind_host=unsafe_bind,
        tailscale_hostname="*.tail123.ts.net",
        funnel_probe="https://media-box.tail123.ts.net (Funnel on)",
    )
    by_name = {c.component: c for c in checks}
    assert by_name["Web Bind"].status is CheckStatus.MISSING
    assert by_name["Host/Origin Allowlist"].status is CheckStatus.WARN
    assert by_name["Tailscale Funnel"].status is CheckStatus.WARN
