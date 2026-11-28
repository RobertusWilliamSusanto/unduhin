"""Security primitives, session auth, CSRF, rate limiting, and headers for Web Edition."""

from __future__ import annotations

import hmac
import re
import secrets
import threading
import time
from dataclasses import dataclass, field
from typing import TYPE_CHECKING

from fastapi import HTTPException, Request, Response, status
from starlette.middleware.base import BaseHTTPMiddleware, RequestResponseEndpoint

from unduhin.config import WEB_MAX_UPLOAD_BYTES
from unduhin.errors import ValidationError

if TYPE_CHECKING:
    from starlette.types import ASGIApp

SESSION_COOKIE_NAME = "unduhin_session"
CSRF_HEADER_NAME = "x-unduhin-csrf"
_TS_HOST_RE = re.compile(r"^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.[a-z0-9-]+\.ts\.net$")

CSP_POLICY = (
    "default-src 'self'; "
    "script-src 'self'; "
    "style-src 'self'; "
    "img-src 'self' data:; "
    "connect-src 'self'; "
    "frame-ancestors 'none'; "
    "base-uri 'none'; "
    "form-action 'self'; "
    "object-src 'none'; "
    "worker-src 'self'"
)

SECURITY_HEADERS: dict[str, str] = {
    "Content-Security-Policy": CSP_POLICY,
    "X-Frame-Options": "DENY",
    "X-Content-Type-Options": "nosniff",
    "Referrer-Policy": "no-referrer",
    "Permissions-Policy": "camera=(), microphone=(), geolocation=(), payment=()",
}


def validate_tailscale_hostname(hostname: str | None) -> str | None:
    """Validate at most one explicit ``<node>.<tailnet>.ts.net`` hostname (no wildcards)."""
    if hostname is None or not hostname.strip():
        return None
    cleaned = hostname.strip().lower().rstrip(".")
    if "*" in cleaned or not _TS_HOST_RE.match(cleaned):
        raise ValidationError("error.invalid_option", detail="tailscale_hostname")
    return cleaned


def validate_bind_host(host: str) -> str:
    """Enforce strictly ``127.0.0.1`` binding; reject ``0.0.0.0`` or non-loopback."""
    if host.strip() != "127.0.0.1":
        raise ValidationError("error.invalid_option", detail="host must be 127.0.0.1")
    return "127.0.0.1"


@dataclass(slots=True)
class WebSecurityConfig:
    """Runtime security configuration for the Web Edition server."""

    host: str = "127.0.0.1"
    port: int = 8000
    tailscale_hostname: str | None = None
    session_token: str = field(default_factory=lambda: secrets.token_urlsafe(32))
    max_upload_bytes: int = WEB_MAX_UPLOAD_BYTES
    session_ttl_seconds: float = 86400.0
    rate_limit_window_seconds: float = 60.0
    rate_limit_max_requests: int = 10
    auth_max_failures: int = 5
    auth_lockout_seconds: float = 300.0

    def __post_init__(self) -> None:
        self.host = validate_bind_host(self.host)
        self.tailscale_hostname = validate_tailscale_hostname(self.tailscale_hostname)

    @property
    def allowed_hosts(self) -> list[str]:
        hosts = ["127.0.0.1", "localhost"]
        if self.tailscale_hostname:
            hosts.append(self.tailscale_hostname)
        return hosts

    @property
    def allowed_origins(self) -> set[str]:
        origins = {
            f"http://127.0.0.1:{self.port}",
            f"http://localhost:{self.port}",
            "http://127.0.0.1",
            "http://localhost",
        }
        if self.tailscale_hostname:
            origins.add(f"https://{self.tailscale_hostname}")
        return origins


class SecurityHeadersMiddleware(BaseHTTPMiddleware):
    """Attach strict CSP, anti-clickjacking, and MIME-sniffing headers to all responses."""

    def __init__(self, app: ASGIApp) -> None:
        super().__init__(app)

    async def dispatch(
        self, request: Request, call_next: RequestResponseEndpoint
    ) -> Response:
        response = await call_next(request)
        for key, value in SECURITY_HEADERS.items():
            response.headers[key] = value
        return response


def is_https_request(request: Request) -> bool:
    """Return True when the request arrived over HTTPS (direct or via Tailscale Serve)."""
    if request.url.scheme.lower() == "https":
        return True
    return request.headers.get("x-forwarded-proto", "").strip().lower() == "https"


def verify_csrf(
    request: Request,
    allowed_origins: set[str],
    *,
    require_json: bool = True,
) -> None:
    """Enforce Origin allowlist, custom CSRF header, and Content-Type on state-changing routes."""
    origin = request.headers.get("origin", "").strip()
    if not origin or origin not in allowed_origins:
        raise HTTPException(
            status_code=status.HTTP_403_FORBIDDEN,
            detail={"code": "FORBIDDEN_ORIGIN_HOST"},
        )

    csrf_val = request.headers.get(CSRF_HEADER_NAME, "").strip()
    if csrf_val != "1":
        raise HTTPException(
            status_code=status.HTTP_403_FORBIDDEN,
            detail={"code": "FORBIDDEN_ORIGIN_HOST"},
        )

    if require_json:
        ctype = request.headers.get("content-type", "").split(";", 1)[0].strip().lower()
        if ctype != "application/json":
            raise HTTPException(
                status_code=status.HTTP_403_FORBIDDEN,
                detail={"code": "FORBIDDEN_ORIGIN_HOST"},
            )


class SessionManager:
    """In-memory session store with constant-time token check and per-session/global limits."""

    def __init__(self, config: WebSecurityConfig) -> None:
        self._config = config
        self._lock = threading.Lock()
        self._sessions: dict[str, float] = {}
        self._failed_auth_times: list[float] = []
        self._locked_until: float = 0.0
        self._global_job_times: list[float] = []
        self._session_job_times: dict[str, list[float]] = {}
        self._global_status_times: list[float] = []
        self._session_status_times: dict[str, list[float]] = {}

    def authenticate(self, candidate_token: str) -> str:
        """Verify launch token with constant-time compare and issue a new session ID."""
        now = time.monotonic()
        with self._lock:
            if now < self._locked_until:
                raise HTTPException(
                    status_code=status.HTTP_429_TOO_MANY_REQUESTS,
                    detail={"code": "RATE_LIMITED"},
                )

            ok = hmac.compare_digest(
                candidate_token.encode("utf-8"),
                self._config.session_token.encode("utf-8"),
            )
            if not ok:
                cutoff = now - self._config.auth_lockout_seconds
                self._failed_auth_times = [t for t in self._failed_auth_times if t >= cutoff]
                self._failed_auth_times.append(now)
                if len(self._failed_auth_times) >= self._config.auth_max_failures:
                    self._locked_until = now + self._config.auth_lockout_seconds
                    raise HTTPException(
                        status_code=status.HTTP_429_TOO_MANY_REQUESTS,
                        detail={"code": "RATE_LIMITED"},
                    )
                raise HTTPException(
                    status_code=status.HTTP_401_UNAUTHORIZED,
                    detail={"code": "UNAUTHORIZED"},
                )

            self._failed_auth_times.clear()
            session_id = secrets.token_urlsafe(32)
            self._sessions[session_id] = now + self._config.session_ttl_seconds
            return session_id

    def verify_session(self, request: Request) -> str:
        """Validate session cookie using constant-time lookup."""
        cookie_val = request.cookies.get(SESSION_COOKIE_NAME, "")
        if not cookie_val:
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail={"code": "UNAUTHORIZED"},
            )
        now = time.monotonic()
        with self._lock:
            matched_id: str | None = None
            expired_ids: list[str] = []
            for sid, exp in self._sessions.items():
                if exp < now:
                    expired_ids.append(sid)
                    continue
                if hmac.compare_digest(cookie_val.encode("utf-8"), sid.encode("utf-8")):
                    matched_id = sid
            for sid in expired_ids:
                self._sessions.pop(sid, None)
                self._session_job_times.pop(sid, None)

            if matched_id is None:
                raise HTTPException(
                    status_code=status.HTTP_401_UNAUTHORIZED,
                    detail={"code": "UNAUTHORIZED"},
                )
            return matched_id

    def check_job_rate_limit(self, session_id: str) -> None:
        """Enforce per-session and global rate limits (never per-IP)."""
        now = time.monotonic()
        cutoff = now - self._config.rate_limit_window_seconds
        with self._lock:
            self._global_job_times = [t for t in self._global_job_times if t >= cutoff]
            sess_times = [
                t for t in self._session_job_times.get(session_id, []) if t >= cutoff
            ]
            if (
                len(self._global_job_times) >= self._config.rate_limit_max_requests
                or len(sess_times) >= self._config.rate_limit_max_requests
            ):
                raise HTTPException(
                    status_code=status.HTTP_429_TOO_MANY_REQUESTS,
                    detail={"code": "RATE_LIMITED"},
                )
            self._global_job_times.append(now)
            sess_times.append(now)
            self._session_job_times[session_id] = sess_times

    def check_status_rate_limit(self, session_id: str, *, max_per_min: int = 30) -> None:
        """Enforce per-session and global rate limit on ``GET /api/status``."""
        now = time.monotonic()
        cutoff = now - 60.0
        with self._lock:
            self._global_status_times = [t for t in self._global_status_times if t >= cutoff]
            sess_times = [
                t for t in self._session_status_times.get(session_id, []) if t >= cutoff
            ]
            if (
                len(self._global_status_times) >= max_per_min
                or len(sess_times) >= max_per_min
            ):
                raise HTTPException(
                    status_code=status.HTTP_429_TOO_MANY_REQUESTS,
                    detail={"code": "RATE_LIMITED"},
                )
            self._global_status_times.append(now)
            sess_times.append(now)
            self._session_status_times[session_id] = sess_times

    def logout(self, session_id: str) -> None:
        """Invalidate a single session."""
        with self._lock:
            self._sessions.pop(session_id, None)
            self._session_job_times.pop(session_id, None)

    def revoke_all(self) -> str:
        """Revoke all active sessions and rotate the launch token."""
        new_token = secrets.token_urlsafe(32)
        with self._lock:
            self._sessions.clear()
            self._session_job_times.clear()
            self._config.session_token = new_token
        return new_token
