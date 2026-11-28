"""Single-worker job manager, state machine, TTL sweeper, and safe file resolution."""

from __future__ import annotations

import logging
import shutil
import threading
import time
import uuid
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from enum import StrEnum
from pathlib import Path
from typing import Literal

from unduhin.config import (
    DEFAULT_AUDIO_BITRATE,
    DEFAULT_MAX_HEIGHT,
    MODE_EXTENSION_MAP,
    STAGING_DIR_PREFIX,
    WEB_ALLOWED_EXTRACTORS,
    WEB_DOWNLOAD_TTL_SECONDS,
    WEB_JOB_META_TTL_SECONDS,
    AdapterDownloadResult,
    MediaInfo,
    MediaMode,
)
from unduhin.doctor import find_ffmpeg
from unduhin.errors import (
    CancelledError,
    PathSecurityError,
    UnduhinError,
    ValidationError,
    classify_exception,
)
from unduhin.i18n import SupportedLang
from unduhin.validators import (
    assert_allowed_extension,
    assert_within_directory,
    cleanup_path_with_retry,
    create_staging_dir,
    validate_post_extract_youtube,
    validate_youtube_url_strict,
)
from unduhin.web.convert import FfmpegRunner, run_hardened_conversion
from unduhin.ytdlp_adapter import (
    CancelCheck,
    MediaAdapter,
    ProgressCallback,
    ProgressEvent,
    YtDlpAdapter,
)

logger = logging.getLogger("unduhin.web.jobs")


class JobStatus(StrEnum):
    """Web Edition job lifecycle states."""

    QUEUED = "queued"
    VALIDATING = "validating"
    DOWNLOADING = "downloading"
    CONVERTING = "converting"
    DONE = "done"
    FAILED = "failed"
    EXPIRED = "expired"
    CANCELLED = "cancelled"


_TERMINAL_STATES = frozenset(
    {JobStatus.DONE, JobStatus.FAILED, JobStatus.EXPIRED, JobStatus.CANCELLED}
)


@dataclass(slots=True)
class JobRecord:
    """In-memory state for a single download or conversion job."""

    job_id: str
    kind: Literal["download", "convert"]
    mode: MediaMode
    status: JobStatus = JobStatus.QUEUED
    progress_pct: float = 0.0
    title_safe: str = ""
    output_ext: str = ""
    error_code: str | None = None
    error_message: str | None = None
    created_at: float = field(default_factory=time.monotonic)
    completed_at: float | None = None
    cancel_event: threading.Event = field(default_factory=threading.Event)
    active_streams: int = 0
    quality: int | None = None
    url: str = ""


def resolve_safe_download_path(job_id: str, downloads_dir: Path, ext: str) -> Path:
    """Validate UUIDv4 ``job_id``, extension allowlist, and containment inside ``downloads_dir``."""
    try:
        parsed_uuid = uuid.UUID(job_id, version=4)
    except ValueError as exc:
        raise PathSecurityError("error.path_security", path="invalid_job_id") from exc

    if str(parsed_uuid) != job_id.lower():
        raise PathSecurityError("error.path_security", path="invalid_job_id")

    if ext not in {".mp3", ".mp4"}:
        raise PathSecurityError("error.path_security", path=ext)

    base_dir = downloads_dir.resolve()
    candidate = (base_dir / f"{parsed_uuid}{ext}").resolve()
    if not candidate.is_relative_to(base_dir):
        raise PathSecurityError("error.path_security", path=str(parsed_uuid))
    if not candidate.is_file():
        raise FileNotFoundError("Download file missing or expired")
    return candidate


class JobManager:
    """Thread-safe single-worker job queue with TTL auto-delete and startup sweeper."""

    def __init__(
        self,
        *,
        work_root: Path,
        adapter: MediaAdapter | None = None,
        max_queue_size: int = 5,
        download_ttl_seconds: float = WEB_DOWNLOAD_TTL_SECONDS,
        meta_ttl_seconds: float = WEB_JOB_META_TTL_SECONDS,
        resolve_dns: bool = True,
        lang: SupportedLang = "id",
        ffmpeg_runner: FfmpegRunner | None = None,
    ) -> None:
        self._work_root = work_root.resolve()
        self._downloads_dir = self._work_root / "downloads"
        self._staging_root = self._work_root / "staging"
        self._downloads_dir.mkdir(parents=True, exist_ok=True)
        self._staging_root.mkdir(parents=True, exist_ok=True)
        self._adapter = adapter or YtDlpAdapter()
        self._max_queue_size = max_queue_size
        self._download_ttl = download_ttl_seconds
        self._meta_ttl = meta_ttl_seconds
        self._resolve_dns = resolve_dns
        self._lang: SupportedLang = lang
        self._ffmpeg_runner = ffmpeg_runner
        self._lock = threading.RLock()
        self._jobs: dict[str, JobRecord] = {}
        self._executor = ThreadPoolExecutor(max_workers=1, thread_name_prefix="unduhin-web")

    @property
    def downloads_dir(self) -> Path:
        return self._downloads_dir

    @property
    def staging_root(self) -> Path:
        return self._staging_root

    def startup_sweep(self) -> int:
        """Remove stale staging dirs and leftover files in downloads_dir at startup."""
        removed = 0
        for child in self._staging_root.iterdir():
            if child.is_dir() and child.name.startswith(STAGING_DIR_PREFIX):
                shutil.rmtree(child, ignore_errors=True)
                removed += 1
        for child in self._downloads_dir.iterdir():
            if child.is_file():
                try:
                    child.unlink(missing_ok=True)
                    removed += 1
                except OSError:
                    pass
        return removed

    def sweep_expired(self, *, now: float | None = None) -> int:
        """Delete expired job files (only when active_streams == 0) and old metadata."""
        cur = time.monotonic() if now is None else now
        cleaned = 0
        with self._lock:
            to_delete_meta: list[str] = []
            for job_id, rec in self._jobs.items():
                if rec.completed_at is None:
                    continue
                age = cur - rec.completed_at
                if rec.status is JobStatus.DONE and age >= self._download_ttl:
                    if rec.active_streams > 0:
                        continue
                    if rec.output_ext:
                        target = self._downloads_dir / f"{job_id}{rec.output_ext}"
                        try:
                            target.unlink(missing_ok=True)
                        except OSError:
                            continue
                    rec.status = JobStatus.EXPIRED
                    cleaned += 1
                elif (
                    rec.status in _TERMINAL_STATES
                    and age >= self._meta_ttl
                    and rec.active_streams == 0
                ):
                    to_delete_meta.append(job_id)

            for job_id in to_delete_meta:
                self._jobs.pop(job_id, None)
        return cleaned

    def submit_download(
        self,
        raw_url: str,
        *,
        mode: MediaMode,
        quality: int | None = None,
    ) -> JobRecord:
        """Validate URL strictly, enqueue download job, and return its ``JobRecord``."""
        validated_url = validate_youtube_url_strict(raw_url, resolve_dns=self._resolve_dns)
        with self._lock:
            active_count = sum(
                1 for r in self._jobs.values() if r.status not in _TERMINAL_STATES
            )
            if active_count >= self._max_queue_size:
                raise ValidationError("error.rate_limited")

            job_id = str(uuid.uuid4())
            rec = JobRecord(
                job_id=job_id,
                kind="download",
                mode=mode,
                quality=quality,
                url=validated_url,
            )
            self._jobs[job_id] = rec
            self._executor.submit(self._run_download_job, job_id)
            logger.info("job_queued job_id=%s mode=%s", job_id, mode.value)
            return rec

    def submit_convert(
        self,
        *,
        staged_dir: Path,
        staged_input: Path,
        demuxer: str,
        mode: MediaMode,
        title_safe: str,
    ) -> JobRecord:
        """Enqueue an offline L2 local conversion job from a validated staging file."""
        with self._lock:
            active_count = sum(
                1 for r in self._jobs.values() if r.status not in _TERMINAL_STATES
            )
            if active_count >= self._max_queue_size:
                raise ValidationError("error.rate_limited")

            job_id = str(uuid.uuid4())
            rec = JobRecord(
                job_id=job_id,
                kind="convert",
                mode=mode,
                title_safe=title_safe[:120],
            )
            self._jobs[job_id] = rec
            self._executor.submit(
                self._run_convert_job,
                job_id,
                staged_dir,
                staged_input,
                demuxer,
            )
            logger.info("convert_queued job_id=%s mode=%s", job_id, mode.value)
            return rec

    def _run_convert_job(
        self,
        job_id: str,
        staged_dir: Path,
        staged_input: Path,
        demuxer: str,
    ) -> None:
        rec = self.get_job(job_id)
        if rec is None:
            cleanup_path_with_retry(staged_dir)
            return
        try:
            with self._lock:
                if rec.cancel_event.is_set() or rec.status is JobStatus.CANCELLED:
                    rec.status = JobStatus.CANCELLED
                    rec.completed_at = time.monotonic()
                    return
                rec.status = JobStatus.CONVERTING
                rec.progress_pct = 20.0

            assert_within_directory(staged_input, staged_dir)
            expected_ext = MODE_EXTENSION_MAP[rec.mode]
            staged_output = staged_dir / f"out{expected_ext}"

            run_hardened_conversion(
                ffmpeg_bin=find_ffmpeg(),
                demuxer=demuxer,
                input_path=staged_input,
                output_path=staged_output,
                mode=rec.mode,
                runner=self._ffmpeg_runner,
            )

            assert_within_directory(staged_output, staged_dir)
            assert_allowed_extension(staged_output, rec.mode)

            dest_path = (self._downloads_dir / f"{job_id}{expected_ext}").resolve()
            if not dest_path.is_relative_to(self._downloads_dir):
                raise PathSecurityError("error.path_security", path=job_id)
            shutil.move(str(staged_output), str(dest_path))

            with self._lock:
                rec.output_ext = expected_ext
                rec.progress_pct = 100.0
                rec.status = JobStatus.DONE
                rec.completed_at = time.monotonic()
            logger.info("convert_done job_id=%s", job_id)
        except UnduhinError as exc:
            with self._lock:
                rec.status = JobStatus.FAILED
                rec.error_code = exc.i18n_key
                rec.error_message = exc.format(self._lang)
                rec.completed_at = time.monotonic()
            logger.info("convert_failed job_id=%s code=%s", job_id, exc.i18n_key)
        except Exception as exc:
            mapped = classify_exception(exc)
            with self._lock:
                rec.status = JobStatus.FAILED
                rec.error_code = mapped.i18n_key
                rec.error_message = mapped.format(self._lang)
                rec.completed_at = time.monotonic()
            logger.info("convert_failed job_id=%s code=%s", job_id, mapped.i18n_key)
        finally:
            cleanup_path_with_retry(staged_dir)

    def get_job(self, job_id: str) -> JobRecord | None:
        try:
            parsed = uuid.UUID(job_id, version=4)
        except ValueError:
            return None
        if str(parsed) != job_id.lower():
            return None
        with self._lock:
            return self._jobs.get(job_id)

    def list_jobs(self) -> list[JobRecord]:
        """Return all current jobs ordered newest-first."""
        with self._lock:
            return sorted(self._jobs.values(), key=lambda r: r.created_at, reverse=True)

    def cancel_job(self, job_id: str) -> tuple[bool, JobRecord | None]:
        """Request cancellation of a non-terminal job."""
        rec = self.get_job(job_id)
        if rec is None:
            return False, None
        with self._lock:
            if rec.status in _TERMINAL_STATES:
                return False, rec
            rec.cancel_event.set()
            if rec.status is JobStatus.QUEUED:
                rec.status = JobStatus.CANCELLED
                rec.completed_at = time.monotonic()
            logger.info("job_cancel_requested job_id=%s", job_id)
            return True, rec

    def acquire_stream(self, job_id: str) -> tuple[Path, str]:
        """Acquire a download path and increment ``active_streams`` to prevent TTL deletion."""
        with self._lock:
            rec = self.get_job(job_id)
            if rec is None or rec.status is JobStatus.EXPIRED:
                raise FileNotFoundError("Job not found or expired")
            if rec.status is not JobStatus.DONE:
                raise RuntimeError("Job not ready")
            path = resolve_safe_download_path(job_id, self._downloads_dir, rec.output_ext)
            rec.active_streams += 1
            safe_name = f"{rec.title_safe or job_id}{rec.output_ext}"
            return path, safe_name

    def release_stream(self, job_id: str) -> None:
        """Decrement ``active_streams`` after streaming finishes."""
        with self._lock:
            rec = self._jobs.get(job_id)
            if rec is not None and rec.active_streams > 0:
                rec.active_streams -= 1

    def shutdown(self) -> None:
        self._executor.shutdown(wait=False, cancel_futures=True)

    def _run_download_job(self, job_id: str) -> None:
        rec = self.get_job(job_id)
        if rec is None:
            return
        with self._lock:
            if rec.cancel_event.is_set() or rec.status is JobStatus.CANCELLED:
                rec.status = JobStatus.CANCELLED
                rec.completed_at = time.monotonic()
                return
            rec.status = JobStatus.VALIDATING

        staging_dir: Path | None = None
        try:
            info = self._extract_info_strict(rec.url)
            if rec.cancel_event.is_set():
                raise CancelledError("error.cancelled")

            if info.is_live or info.live_status in {"is_live", "is_upcoming"}:
                raise ValidationError("error.live_stream_unsupported")
            if info.is_drm:
                raise ValidationError("error.drm_protected")

            validate_post_extract_youtube(info)

            with self._lock:
                rec.title_safe = (info.title or "media")[:120]
                rec.status = JobStatus.DOWNLOADING
                rec.progress_pct = 5.0

            staging_dir = create_staging_dir(self._staging_root)
            bitrate = rec.quality if (rec.mode is MediaMode.AUDIO and rec.quality) else DEFAULT_AUDIO_BITRATE
            max_h = rec.quality if (rec.mode is MediaMode.VIDEO and rec.quality) else DEFAULT_MAX_HEIGHT

            def _on_progress(evt: ProgressEvent) -> None:
                if evt.total_bytes and evt.total_bytes > 0:
                    pct = min(95.0, (evt.downloaded_bytes / evt.total_bytes) * 90.0)
                    with self._lock:
                        rec.progress_pct = pct

            dl_res = self._download_strict(
                url=rec.url,
                mode=rec.mode,
                audio_bitrate=bitrate,
                max_height=max_h,
                staging_dir=staging_dir,
                progress_callback=_on_progress,
                cancel_check=rec.cancel_event.is_set,
            )

            with self._lock:
                rec.status = JobStatus.CONVERTING
                rec.progress_pct = 96.0

            assert_within_directory(dl_res.filepath, staging_dir)
            assert_allowed_extension(dl_res.filepath, rec.mode)

            expected_ext = MODE_EXTENSION_MAP[rec.mode]
            dest_path = (self._downloads_dir / f"{job_id}{expected_ext}").resolve()
            if not dest_path.is_relative_to(self._downloads_dir):
                raise PathSecurityError("error.path_security", path=job_id)

            shutil.move(str(dl_res.filepath), str(dest_path))

            with self._lock:
                rec.output_ext = expected_ext
                rec.progress_pct = 100.0
                rec.status = JobStatus.DONE
                rec.completed_at = time.monotonic()
            logger.info("job_done job_id=%s", job_id)
        except CancelledError:
            with self._lock:
                rec.status = JobStatus.CANCELLED
                rec.error_code = "CANCELLED"
                rec.completed_at = time.monotonic()
            logger.info("job_cancelled job_id=%s", job_id)
        except UnduhinError as exc:
            with self._lock:
                rec.status = JobStatus.FAILED
                rec.error_code = exc.i18n_key
                rec.error_message = exc.format(self._lang)
                rec.completed_at = time.monotonic()
            logger.info("job_failed job_id=%s code=%s", job_id, exc.i18n_key)
        except Exception as exc:
            mapped = classify_exception(exc)
            with self._lock:
                rec.status = JobStatus.FAILED
                rec.error_code = mapped.i18n_key
                rec.error_message = mapped.format(self._lang)
                rec.completed_at = time.monotonic()
            logger.info("job_failed job_id=%s code=%s", job_id, mapped.i18n_key)
        finally:
            if staging_dir is not None:
                cleanup_path_with_retry(staging_dir)

    def _extract_info_strict(self, url: str) -> MediaInfo:
        if isinstance(self._adapter, YtDlpAdapter):
            import yt_dlp

            from unduhin.doctor import find_deno
            from unduhin.ytdlp_adapter import build_ydl_opts, normalize_info_dict

            opts = build_ydl_opts(
                download=False,
                allow_playlist=False,
                deno_path=find_deno(),
                allowed_extractors=WEB_ALLOWED_EXTRACTORS,
            )
            with yt_dlp.YoutubeDL(opts) as ydl:
                raw = ydl.extract_info(url, download=False)
            if not isinstance(raw, dict):
                raise ValidationError("error.invalid_url", url="invalid")
            return normalize_info_dict(raw, fallback_url=url)
        return self._adapter.extract_info(url, allow_playlist=False)

    def _download_strict(
        self,
        *,
        url: str,
        mode: MediaMode,
        audio_bitrate: int,
        max_height: int,
        staging_dir: Path,
        progress_callback: ProgressCallback | None,
        cancel_check: CancelCheck | None,
    ) -> AdapterDownloadResult:
        if isinstance(self._adapter, YtDlpAdapter):
            import yt_dlp
            from yt_dlp.utils import DownloadCancelled

            from unduhin.doctor import find_deno, find_ffmpeg
            from unduhin.ytdlp_adapter import build_ydl_opts

            opts = build_ydl_opts(
                download=True,
                mode=mode,
                audio_bitrate=audio_bitrate,
                max_height=max_height,
                staging_dir=staging_dir,
                allow_playlist=False,
                deno_path=find_deno(),
                ffmpeg_path=find_ffmpeg(),
                allowed_extractors=WEB_ALLOWED_EXTRACTORS,
            )
            try:
                with yt_dlp.YoutubeDL(opts) as ydl:
                    raw = ydl.extract_info(url, download=True)
            except DownloadCancelled as exc:
                raise CancelledError("error.cancelled") from exc
            if not isinstance(raw, dict):
                raise ValidationError("error.invalid_url", url="invalid")
            dls = raw.get("requested_downloads") or []
            if not dls or not isinstance(dls[0], dict) or not dls[0].get("filepath"):
                raise ValidationError("error.invalid_url", url="missing_filepath")
            from unduhin.config import AdapterDownloadResult
            from unduhin.ytdlp_adapter import normalize_info_dict

            return AdapterDownloadResult(
                filepath=Path(str(dls[0]["filepath"])),
                info=normalize_info_dict(raw, fallback_url=url),
            )
        return self._adapter.download(
            url,
            mode=mode,
            audio_bitrate=audio_bitrate,
            max_height=max_height,
            staging_dir=staging_dir,
            allow_playlist=False,
            progress_callback=progress_callback,
            cancel_check=cancel_check,
        )
