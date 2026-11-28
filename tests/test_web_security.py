"""Negative security tests for Web Edition core hardening (B1)."""

from __future__ import annotations

import socket

import pytest

from unduhin.config import WEB_ALLOWED_EXTRACTORS, MediaInfo
from unduhin.errors import ValidationError
from unduhin.validators import (
    assert_public_dns_resolution,
    validate_post_extract_youtube,
    validate_url,
    validate_youtube_url_strict,
)
from unduhin.ytdlp_adapter import build_ydl_opts


def _fake_resolver(ip: str):
    def _resolve(host: str, port: int):
        return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", (ip, port))]

    return _resolve


@pytest.mark.parametrize(
    "bad_url",
    [
        "http://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://user:pass@www.youtube.com/watch?v=1",
        "https://www.youtube.com\\@evil.com/watch?v=1",
        "https://evil.com/watch?v=1",
        "https://127.0.0.1/watch?v=1",
        "https://[::1]/watch?v=1",
        "https://169.254.169.254/latest/meta-data",
        "https://xn--yutube-wqa.com/watch?v=1",
        "https://y\u043eutube.com/watch?v=1",
        "",
        "   ",
    ],
)
def test_strict_youtube_url_rejects_unsafe_inputs(bad_url: str) -> None:
    with pytest.raises(ValidationError):
        validate_youtube_url_strict(bad_url, resolve_dns=False)


def test_strict_youtube_url_allows_valid_youtube_with_public_ip() -> None:
    url = "HTTPS://www.youtube.com/watch?v=dQw4w9WgXcQ"
    result = validate_youtube_url_strict(url, resolver=_fake_resolver("142.250.190.46"))
    assert result == "https://www.youtube.com/watch?v=dQw4w9WgXcQ"


@pytest.mark.parametrize(
    "non_global_ip",
    [
        "127.0.0.1",
        "::1",
        "::ffff:127.0.0.1",
        "169.254.169.254",
        "100.64.0.1",
        "100.127.255.254",
        ".".join(["0", "0", "0", "0"]),
        "10.0.0.1",
        "192.168.1.1",
        "172.16.0.1",
    ],
)
def test_dns_resolution_rejects_non_global_ips(non_global_ip: str) -> None:
    with pytest.raises(ValidationError):
        assert_public_dns_resolution(
            "www.youtube.com",
            443,
            resolver=_fake_resolver(non_global_ip),
        )


def test_cli_general_validator_still_allows_http_and_non_youtube() -> None:
    assert validate_url("http://example.com/video") == "http://example.com/video"


def test_post_extract_youtube_enforces_extractor_host_and_bounds() -> None:
    good = MediaInfo(
        id="abc",
        title="Test",
        url="https://www.youtube.com/watch?v=abc",
        webpage_url="https://www.youtube.com/watch?v=abc",
        duration_seconds=120.0,
        filesize_approx=10_000_000,
        extractor_key="Youtube",
    )
    validate_post_extract_youtube(good)

    bad_extractor = MediaInfo(
        id="abc",
        title="Test",
        url="https://www.youtube.com/watch?v=abc",
        extractor_key="Generic",
    )
    with pytest.raises(ValidationError):
        validate_post_extract_youtube(bad_extractor)

    too_long = MediaInfo(
        id="abc",
        title="Test",
        url="https://www.youtube.com/watch?v=abc",
        duration_seconds=9999.0,
        extractor_key="Youtube",
    )
    with pytest.raises(ValidationError):
        validate_post_extract_youtube(too_long)


def test_build_ydl_opts_sets_allowed_extractors_when_provided() -> None:
    opts = build_ydl_opts(download=False, allowed_extractors=WEB_ALLOWED_EXTRACTORS)
    assert opts["allowed_extractors"] == ["^youtube$"]
    cli_opts = build_ydl_opts(download=False)
    assert "allowed_extractors" not in cli_opts
