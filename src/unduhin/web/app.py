"""FastAPI application factory and uvicorn runner for unduhin Web Edition."""

from __future__ import annotations

import socket
import tempfile
import time
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Annotated, Literal

from fastapi import (
    Depends,
    FastAPI,
    File,
    Form,
    HTTPException,
    Request,
    Response,
    UploadFile,
    status,
)
from fastapi.responses import FileResponse, JSONResponse, StreamingResponse
from pydantic import BaseModel, Field
from starlette.middleware.trustedhost import TrustedHostMiddleware

from unduhin.config import MediaMode
from unduhin.doctor import CheckStatus, find_deno, find_ffmpeg, run_doctor
from unduhin.errors import ValidationError
from unduhin.validators import cleanup_path_with_retry, create_staging_dir, sanitize_filename
from unduhin.web.connectivity import ConnectivityMonitor
from unduhin.web.convert import (
    FfmpegRunner,
    detect_demuxer_from_magic_bytes,
    validate_upload_extension,
)
from unduhin.web.jobs import JobManager, JobStatus
from unduhin.web.security import (
    SESSION_COOKIE_NAME,
    SecurityHeadersMiddleware,
    SessionManager,
    WebSecurityConfig,
    is_https_request,
    verify_csrf,
)
from unduhin.ytdlp_adapter import MediaAdapter

_STATIC_DIR = Path(__file__).resolve().parent / "static"
_ALLOWED_STATIC_FILES: dict[str, str] = {
    "style.css": "text/css; charset=utf-8",
    "app.js": "application/javascript; charset=utf-8",
    "status.js": "application/javascript; charset=utf-8",
    "icon.svg": "image/svg+xml",
}


class AuthSessionRequest(BaseModel):
    token: str = Field(min_length=1, max_length=256)


class CreateJobRequest(BaseModel):
    url: str = Field(min_length=1, max_length=2048)
    format: Literal["mp3", "mp4"]
    quality: int | None = Field(default=None, ge=64, le=4320)


def _default_internet_check() -> bool:
    try:
        with socket.create_connection(("1.1.1.1", 443), timeout=1.5):
            return True
    except OSError:
        return False


def create_app(
    *,
    config: WebSecurityConfig | None = None,
    adapter: MediaAdapter | None = None,
    work_root: Path | None = None,
    resolve_dns: bool = True,
    internet_check: Callable[[], bool] | None = None,
    ffmpeg_runner: FfmpegRunner | None = None,
    connectivity_monitor: ConnectivityMonitor | None = None,
) -> FastAPI:
    """Create the hardened FastAPI Web Edition application."""
    cfg = config or WebSecurityConfig()
    root_dir = work_root or Path(tempfile.mkdtemp(prefix="unduhin-web-"))
    sessions = SessionManager(cfg)
    jobs = JobManager(
        work_root=root_dir,
        adapter=adapter,
        resolve_dns=resolve_dns,
        ffmpeg_runner=ffmpeg_runner,
    )
    jobs.startup_sweep()
    net_check = internet_check or _default_internet_check
    monitor = connectivity_monitor or ConnectivityMonitor(
        probe=internet_check if internet_check is not None else None
    )

    app = FastAPI(
        title="unduhin",
        docs_url=None,
        redoc_url=None,
        openapi_url=None,
    )
    app.state.config = cfg
    app.state.sessions = sessions
    app.state.jobs = jobs

    # Middleware order: outer TrustedHostMiddleware -> SecurityHeadersMiddleware
    app.add_middleware(SecurityHeadersMiddleware)
    app.add_middleware(
        TrustedHostMiddleware,
        allowed_hosts=cfg.allowed_hosts,
        www_redirect=False,
    )

    def _require_session(request: Request) -> str:
        return sessions.verify_session(request)

    def _require_csrf_json(request: Request) -> None:
        verify_csrf(request, cfg.allowed_origins, require_json=True)

    def _require_csrf_multipart(request: Request) -> None:
        verify_csrf(request, cfg.allowed_origins, require_json=False)

    @app.get("/")
    def index() -> FileResponse:
        return FileResponse(_STATIC_DIR / "index.html", media_type="text/html; charset=utf-8")

    @app.get("/manifest.json")
    def manifest() -> FileResponse:
        return FileResponse(
            _STATIC_DIR / "manifest.json",
            media_type="application/manifest+json; charset=utf-8",
        )

    @app.get("/sw.js")
    def service_worker() -> FileResponse:
        return FileResponse(
            _STATIC_DIR / "sw.js",
            media_type="application/javascript; charset=utf-8",
            headers={"Cache-Control": "no-cache"},
        )

    @app.get("/static/{filename}")
    def static_asset(filename: str) -> FileResponse:
        media_type = _ALLOWED_STATIC_FILES.get(filename)
        if media_type is None:
            raise HTTPException(status_code=status.HTTP_404_NOT_FOUND)
        return FileResponse(_STATIC_DIR / filename, media_type=media_type)

    @app.get("/api/health")
    def health() -> JSONResponse:
        ffmpeg_ok = find_ffmpeg() is not None
        deno_ok = find_deno() is not None
        net_ok = net_check()
        payload = {
            "status": "ok" if ffmpeg_ok else "degraded",
            "ffmpeg": ffmpeg_ok,
            "deno": deno_ok,
            "internet_reachable": net_ok,
        }
        code = status.HTTP_200_OK if ffmpeg_ok else status.HTTP_503_SERVICE_UNAVAILABLE
        return JSONResponse(payload, status_code=code)

    @app.get("/api/status")
    def get_realtime_status(
        session_id: str = Depends(_require_session),
    ) -> JSONResponse:
        sessions.check_status_rate_limit(session_id)
        monitor.record_client_activity()
        snap = monitor.get_status()
        payload = {
            "engine": "ok",
            "internet": snap.internet,
            "checked_at": snap.checked_at,
            "ffmpeg": find_ffmpeg() is not None,
        }
        return JSONResponse(payload, headers={"Cache-Control": "no-store"})

    @app.get("/api/system")
    def get_system_summary(
        _session_id: str = Depends(_require_session),
    ) -> JSONResponse:
        report = run_doctor()
        by_name = {c.component.lower(): c.status for c in report.checks}

        def _map(st: CheckStatus | None) -> str:
            if st is CheckStatus.OK:
                return "ok"
            if st is CheckStatus.WARN:
                return "warn"
            return "missing"

        payload = {
            "ffmpeg": _map(by_name.get("ffmpeg")),
            "deno": _map(by_name.get("deno")),
            "ytdlp": _map(by_name.get("yt-dlp")),
            "mode": "remote" if cfg.tailscale_hostname else "local",
        }
        return JSONResponse(payload, headers={"Cache-Control": "no-store"})

    @app.post("/api/auth/session")
    def create_session(
        body: AuthSessionRequest,
        request: Request,
        response: Response,
        _: None = Depends(_require_csrf_json),
    ) -> dict[str, str]:
        session_id = sessions.authenticate(body.token)
        response.set_cookie(
            key=SESSION_COOKIE_NAME,
            value=session_id,
            httponly=True,
            samesite="lax",
            secure=is_https_request(request),
            path="/",
            max_age=int(cfg.session_ttl_seconds),
        )
        return {"status": "authenticated"}

    @app.post("/api/auth/logout")
    def logout(
        request: Request,
        response: Response,
        session_id: str = Depends(_require_session),
        _: None = Depends(_require_csrf_json),
    ) -> dict[str, str]:
        sessions.logout(session_id)
        response.delete_cookie(SESSION_COOKIE_NAME, path="/")
        return {"status": "logged_out"}

    @app.post("/api/auth/revoke")
    def revoke_all(
        response: Response,
        _session_id: str = Depends(_require_session),
        _: None = Depends(_require_csrf_json),
    ) -> dict[str, str]:
        sessions.revoke_all()
        response.delete_cookie(SESSION_COOKIE_NAME, path="/")
        return {"status": "revoked"}

    @app.post("/api/jobs", status_code=status.HTTP_202_ACCEPTED)
    def create_job(
        body: CreateJobRequest,
        session_id: str = Depends(_require_session),
        _: None = Depends(_require_csrf_json),
    ) -> dict[str, str]:
        if not net_check():
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail={"code": "NETWORK_OFFLINE"},
            )
        jobs.sweep_expired()
        sessions.check_job_rate_limit(session_id)
        mode = MediaMode.AUDIO if body.format == "mp3" else MediaMode.VIDEO
        try:
            rec = jobs.submit_download(body.url, mode=mode, quality=body.quality)
        except ValidationError as exc:
            if exc.i18n_key == "error.rate_limited":
                raise HTTPException(
                    status_code=status.HTTP_429_TOO_MANY_REQUESTS,
                    detail={"code": "RATE_LIMITED"},
                ) from exc
            raise HTTPException(
                status_code=status.HTTP_400_BAD_REQUEST,
                detail={"code": "INVALID_URL"},
            ) from exc
        return {"job_id": rec.job_id, "status": rec.status.value}

    @app.get("/api/jobs")
    def list_jobs(
        _session_id: str = Depends(_require_session),
    ) -> dict[str, list[dict[str, object]]]:
        jobs.sweep_expired()
        now = time.monotonic()
        items: list[dict[str, object]] = []
        for rec in jobs.list_jobs():
            ttl_rem: int | None = None
            if rec.status is JobStatus.DONE and rec.completed_at is not None:
                ttl_rem = int(max(0.0, jobs._download_ttl - (now - rec.completed_at)))
            items.append(
                {
                    "job_id": rec.job_id,
                    "kind": rec.kind,
                    "mode": rec.mode.value,
                    "status": rec.status.value,
                    "progress_pct": rec.progress_pct,
                    "title_safe": rec.title_safe,
                    "error_code": rec.error_code,
                    "ttl_remaining_seconds": ttl_rem,
                }
            )
        return {"jobs": items}

    @app.post("/api/convert", status_code=status.HTTP_202_ACCEPTED)
    async def create_convert_job(
        file: Annotated[UploadFile, File()],
        format: Annotated[Literal["mp3", "mp4"], Form()],
        session_id: str = Depends(_require_session),
        _: None = Depends(_require_csrf_multipart),
    ) -> dict[str, str]:
        jobs.sweep_expired()
        sessions.check_job_rate_limit(session_id)
        try:
            ext = validate_upload_extension(file.filename or "")
        except ValidationError as exc:
            raise HTTPException(
                status_code=status.HTTP_400_BAD_REQUEST,
                detail={"code": "INVALID_INPUT"},
            ) from exc

        staged_dir = create_staging_dir(jobs.staging_root)
        staged_input = staged_dir / f"upload{ext}"
        total = 0
        try:
            with staged_input.open("wb") as out_fh:
                while chunk := await file.read(65536):
                    total += len(chunk)
                    if total > cfg.max_upload_bytes:
                        raise HTTPException(
                            status_code=status.HTTP_413_CONTENT_TOO_LARGE,
                            detail={"code": "LIMIT_EXCEEDED"},
                        )
                    out_fh.write(chunk)

            with staged_input.open("rb") as in_fh:
                header = in_fh.read(64)
            demuxer = detect_demuxer_from_magic_bytes(header)
        except HTTPException:
            cleanup_path_with_retry(staged_dir)
            raise
        except ValidationError as exc:
            cleanup_path_with_retry(staged_dir)
            raise HTTPException(
                status_code=status.HTTP_400_BAD_REQUEST,
                detail={"code": "INVALID_INPUT"},
            ) from exc
        except Exception as exc:
            cleanup_path_with_retry(staged_dir)
            raise HTTPException(
                status_code=status.HTTP_400_BAD_REQUEST,
                detail={"code": "INVALID_INPUT"},
            ) from exc

        mode = MediaMode.AUDIO if format == "mp3" else MediaMode.VIDEO
        title_safe = sanitize_filename(Path(file.filename or "media").stem)
        try:
            rec = jobs.submit_convert(
                staged_dir=staged_dir,
                staged_input=staged_input,
                demuxer=demuxer,
                mode=mode,
                title_safe=title_safe,
            )
        except ValidationError as exc:
            cleanup_path_with_retry(staged_dir)
            raise HTTPException(
                status_code=status.HTTP_429_TOO_MANY_REQUESTS,
                detail={"code": "RATE_LIMITED"},
            ) from exc
        return {"job_id": rec.job_id, "status": rec.status.value}

    @app.get("/api/jobs/{job_id}")
    def get_job_status(
        job_id: str,
        _session_id: str = Depends(_require_session),
    ) -> dict[str, object]:
        jobs.sweep_expired()
        rec = jobs.get_job(job_id)
        if rec is None:
            raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail={"code": "NOT_FOUND"})
        ttl_remaining: int | None = None
        if rec.status is JobStatus.DONE and rec.completed_at is not None:
            rem = max(0.0, jobs._download_ttl - (time.monotonic() - rec.completed_at))
            ttl_remaining = int(rem)
        return {
            "job_id": rec.job_id,
            "status": rec.status.value,
            "progress_pct": rec.progress_pct,
            "title_safe": rec.title_safe,
            "error_code": rec.error_code,
            "error_message": rec.error_message,
            "ttl_remaining_seconds": ttl_remaining,
        }

    @app.post("/api/jobs/{job_id}/cancel")
    def cancel_job(
        job_id: str,
        _session_id: str = Depends(_require_session),
        _: None = Depends(_require_csrf_json),
    ) -> dict[str, str]:
        cancelled, rec = jobs.cancel_job(job_id)
        if rec is None:
            raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail={"code": "NOT_FOUND"})
        if not cancelled:
            raise HTTPException(
                status_code=status.HTTP_409_CONFLICT,
                detail={"code": "INVALID_STATE"},
            )
        return {"job_id": rec.job_id, "status": JobStatus.CANCELLED.value}

    @app.get("/api/jobs/{job_id}/download")
    def download_job(
        job_id: str,
        _session_id: str = Depends(_require_session),
    ) -> StreamingResponse:
        try:
            file_path, raw_name = jobs.acquire_stream(job_id)
        except FileNotFoundError as exc:
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND,
                detail={"code": "NOT_FOUND"},
            ) from exc
        except RuntimeError as exc:
            raise HTTPException(
                status_code=status.HTTP_409_CONFLICT,
                detail={"code": "NOT_READY"},
            ) from exc

        safe_disp = sanitize_filename(Path(raw_name).stem) + file_path.suffix
        media_type = "audio/mpeg" if file_path.suffix == ".mp3" else "video/mp4"

        def _iter_file() -> Iterator[bytes]:
            try:
                with file_path.open("rb") as fh:
                    while chunk := fh.read(65536):
                        yield chunk
            finally:
                jobs.release_stream(job_id)

        return StreamingResponse(
            _iter_file(),
            media_type=media_type,
            headers={
                "Content-Disposition": f'attachment; filename="{safe_disp}"',
                "X-Content-Type-Options": "nosniff",
            },
        )

    return app


def run_web_server(
    *,
    host: str = "127.0.0.1",
    port: int = 8000,
    tailscale_hostname: str | None = None,
) -> None:
    """Launch uvicorn bound strictly to ``127.0.0.1`` with Server header & access logs off."""
    import uvicorn

    cfg = WebSecurityConfig(
        host=host,
        port=port,
        tailscale_hostname=tailscale_hostname,
    )
    app = create_app(config=cfg)
    uvicorn.run(
        app,
        host="127.0.0.1",
        port=cfg.port,
        server_header=False,
        access_log=False,
    )
