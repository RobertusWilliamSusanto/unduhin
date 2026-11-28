"""Real-time connectivity monitor using TLS-only handshake to a constant YouTube host."""

from __future__ import annotations

import socket
import ssl
import threading
import time
from collections.abc import Callable
from dataclasses import dataclass
from typing import Literal

InternetState = Literal["up", "down", "unknown"]
ProbeFn = Callable[[], bool]
ClockFn = Callable[[], float]

CONSTANT_YOUTUBE_PROBE_HOST = "www.youtube.com"
CONSTANT_YOUTUBE_PROBE_PORT = 443
PROBE_TIMEOUT_SECONDS = 3.0


def default_tls_probe() -> bool:
    """Perform a minimal TLS handshake (no HTTP, no data) to the constant YouTube host."""
    ctx = ssl.create_default_context()
    try:
        with (
            socket.create_connection(
                (CONSTANT_YOUTUBE_PROBE_HOST, CONSTANT_YOUTUBE_PROBE_PORT),
                timeout=PROBE_TIMEOUT_SECONDS,
            ) as raw_sock,
            ctx.wrap_socket(raw_sock, server_hostname=CONSTANT_YOUTUBE_PROBE_HOST),
        ):
            return True
    except (OSError, ssl.SSLError):
        return False


@dataclass(frozen=True, slots=True)
class ConnectivitySnapshot:
    """Cached connectivity state returned by ``GET /api/status``."""

    internet: InternetState
    checked_at: float | None


class ConnectivityMonitor:
    """Thread-safe connectivity monitor with active-client gating, caching, and hysteresis."""

    def __init__(
        self,
        *,
        probe: ProbeFn | None = None,
        clock: ClockFn | None = None,
        cache_ttl_seconds: float = 5.0,
        active_window_seconds: float = 30.0,
        down_threshold: int = 2,
    ) -> None:
        self._probe = probe or default_tls_probe
        self._clock = clock or time.monotonic
        self._cache_ttl = max(5.0, cache_ttl_seconds)
        self._active_window = active_window_seconds
        self._down_threshold = max(1, down_threshold)
        self._lock = threading.Lock()
        self._state: InternetState = "unknown"
        self._last_checked_at: float | None = None
        self._last_client_at: float | None = None
        self._consecutive_failures: int = 0

    def record_client_activity(self) -> None:
        """Mark that an authenticated UI client polled ``/api/status``."""
        with self._lock:
            self._last_client_at = self._clock()

    def get_status(self) -> ConnectivitySnapshot:
        """Return cached status, probing only when a client is active and cache expired."""
        now = self._clock()
        with self._lock:
            is_active = (
                self._last_client_at is not None
                and (now - self._last_client_at) <= self._active_window
            )
            cache_valid = (
                self._last_checked_at is not None
                and (now - self._last_checked_at) < self._cache_ttl
            )
            if not is_active or cache_valid:
                return ConnectivitySnapshot(
                    internet=self._state,
                    checked_at=self._last_checked_at,
                )

        ok = self._probe()
        checked_now = self._clock()
        with self._lock:
            self._last_checked_at = checked_now
            if ok:
                self._consecutive_failures = 0
                self._state = "up"
            else:
                self._consecutive_failures += 1
                if self._consecutive_failures >= self._down_threshold:
                    self._state = "down"
            return ConnectivitySnapshot(
                internet=self._state,
                checked_at=self._last_checked_at,
            )
