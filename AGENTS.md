# AGENTS.md — AI Coding Agent Instructions for `unduhin`

## 1. Project Overview & Tech Stack
`unduhin` is a local-first media downloader and converter (MP3/MP4) built for non-technical users to avoid ad-heavy, malware-ridden online converter sites.
The existing codebase (`v0.1.0`) provides a Python CLI (`typer` + `rich`) and an optional localhost Gradio 6 UI (`unduhin[ui]`) backed by `yt-dlp` and `FFmpeg`.
This document governs the **web edition** evolution: keeping all download/conversion logic in the core library (`src/unduhin/`) while exposing a thin, localhost-only web adapter (`127.0.0.1`).

- **OS / Runtime:** Windows primary dev (`d:\unduhin`, tools via `winget`); `[FACT from repo]` `requires-python = ">=3.11"` (CI tests 3.11–3.13); `[PROPOSED web edition]` target Python `3.12+`.
- **Core Stack `[FACT from repo]`:** `yt-dlp[default]>=2026.10.26` (in-process Python API `yt_dlp.YoutubeDL`), `typer>=0.15.0,<1.0.0`, `rich>=13.9.0,<16.0.0`, `gradio>=6.0.0,<7.0.0` (optional `[ui]`), system binaries `FFmpeg` (required) and `Deno >= 2.3.0` (recommended for YouTube JS challenges).
- **Web Edition Stack `[PROPOSED / REVISI-F0.3]`:** Thin ASGI web adapter (`FastAPI` + `uvicorn`, `docs_url=None`, `server_header=False`, `access_log=False`). Exact pinned versions + hashes in `requirements.lock` via `uv pip compile --generate-hashes`.
- **Dev Tools `[FACT from repo + REVISI-F0.3]`:** `pytest>=8.0.0,<10.0.0`, `ruff>=0.9.0,<1.0.0`, `mypy>=1.14.0,<3.0.0`, plus `bandit` & `pip-audit` for security gates.

## 2. Commands
Run from repo root (`d:\unduhin`):

| Task | Command | Status |
|---|---|---|
| Setup (dev + ui) | `uv venv && uv pip install -e ".[dev,ui]"` | `[FACT from repo]` |
| Run CLI | `uv run unduhin --help` | `[FACT from repo]` |
| Run Web UI (current) | `uv run unduhin ui --port 7860` | `[FACT from repo]` |
| Run Web Edition API | `TODO: uvicorn unduhin.web:app --host 127.0.0.1 --port 8000` | `[PROPOSED]` |
| Test (offline suite) | `uv run --no-sync pytest -v` | `[FACT from repo]` |
| Test (with network) | `uv run --no-sync pytest -v -m "network"` | `[FACT from repo]` |
| Lint | `uv run --no-sync ruff check src tests` | `[FACT from repo]` |
| Type-check | `uv run --no-sync mypy src/unduhin` | `[FACT from repo]` |
| Security scan | `TODO: uv run pip-audit` (not yet in `pyproject.toml`/CI) | `[PROPOSED]` |

## 3. Directory Structure & Module Responsibilities
```text
d:\unduhin\
├── AGENTS.md               # [REVISI-F0.2] Moved to repo root; AI coding agent rules
├── docs/                   # DESIGN.md (baseline), MANUAL_TEST.md, ARSITEKTUR.md
├── src/unduhin/
│   ├── config.py           # Immutable dataclasses, enums, defaults, hardening bounds
│   ├── errors.py           # UnduhinError hierarchy & yt-dlp/OS exception mapper
│   ├── i18n.py             # Locale resolver & EN/ID message catalog
│   ├── validators.py       # URL validation, filename sanitization, 240-char path cap, containment
│   ├── doctor.py           # Offline Required (Python/yt-dlp/FFmpeg) & Recommended (Deno/ejs) checks
│   ├── ytdlp_adapter.py    # Sole module importing yt_dlp (lazy); builds safe ydl_opts
│   ├── pipeline.py         # Core orchestration, staging dirs (.unduhin-tmp-*), retries, cleanup
│   ├── cli.py              # Thin Typer CLI adapter (lazy imports)
│   ├── ui.py               # Existing optional Gradio 6 localhost UI
│   └── web/                # [PROPOSED] Thin web edition adapter (API routes, job manager, static HTML/JS)
└── tests/                  # Offline unit/UI tests (network/integration deselected by default)
```
**Rule:** Download/conversion logic MUST stay in `pipeline.py` / `ytdlp_adapter.py`. The web layer (`ui.py` or `web/`) MUST remain a thin adapter.

## 4. Coding Conventions
- **Typing:** `from __future__ import annotations` in all modules; `mypy --strict` MUST pass on `src/unduhin`. Isolate untyped third-party libraries (`yt_dlp`, `gradio`) behind typed `Protocol` boundaries.
- **Formatting / Linting:** `ruff` line-length `100`, rules `E, F, W, I, UP, B, S, SIM, RUF` (`E501` ignored).
- **Error Handling:** Map external errors in `errors.py` to `UnduhinError` subclasses with localized `i18n` keys. Never expose raw tracebacks or internal paths to end users unless `--verbose` is set in CLI (never in web responses).
- **Logging:** Use structured/redacted logging. Never log full URLs (strip query params / video IDs if sensitive, or log job ID + domain/error code only) and never log user filesystem paths to web clients.
- **Naming:** `snake_case` for functions/modules/variables, `PascalCase` for classes/dataclasses/enums, `UPPER_SNAKE_CASE` for constants in `config.py`.

## 5. Security Rules (NON-NEGOTIABLE)
- **Localhost Only:** The server MUST bind to `127.0.0.1` by default. Public/unauthenticated `0.0.0.0` binding MUST NOT be supported.
- **No Public Tunnels / Cloud Engine `[REVISI-F0.2]`:** Tailscale Funnel, public tunnels (ngrok/cloudflared), and hosting the download engine on cloud/VPS/serverless MUST NOT be used. Remote phone/desktop access is optional via private **Tailscale Serve** proxying to `127.0.0.1`.
- **Host & Origin Allowlist `[REVISI-F0.2]`:** Web endpoints MUST enforce an explicit `Host` header allowlist (`127.0.0.1`, `localhost`, and at most ONE explicitly configured `*.ts.net` hostname — no wildcards) and matching `Origin`/`Referer` allowlist on state-changing requests.
- **Identity Headers Untrusted by Default `[REVISI-F0.2]`:** MUST NOT trust Tailscale identity headers (`Tailscale-User-Login`, etc.) for authentication unless an explicit ADR is approved and local proxy header spoofing is mitigated; default to app-level pairing token/PIN.
- **Budget Guard `[REVISI-F0.2]`:** All components MUST be free and OSS-compatible (Rp0 recurring cost). MUST NOT introduce paid APIs, paid residential proxies, paid DBs, or paid domains.
- **Zero Telemetry & Zero Third-Party Assets:** MUST NOT include analytics, telemetry, ads, external CDNs, external fonts (`GoogleFont`), or third-party scripts. PWA assets MUST be self-hosted same-origin.
- **SSRF & URL Validation `[REVISI-F0.3]`:** Keep separate profiles: `CLI_GENERAL` (unchanged) and `WEB_YOUTUBE_STRICT` (`https://` only, YouTube hostname allowlist, reject userinfo/backslash, DNS resolve rejecting `not ip.is_global` after unwrapping `ipv4_mapped`, `allowed_extractors=["^youtube$"]`, and post-`extract_info` check of `extractor_key == "Youtube"`).
- **Session Auth, CSRF & Rate Limit `[REVISI-F0.3]`:** Require random per-launch session token in ALL modes (URL fragment `#token=...` -> `POST /api/auth/session` exchanging for `HttpOnly; SameSite=Lax` cookie, `Secure` on HTTPS only; `hmac.compare_digest`). Enforce per-session + global rate limit/lockout (NOT per-IP). Enforce `Content-Type: application/json`, custom header (`X-Unduhin-CSRF`), `Origin` allowlist, and NO CORS (`CORSMiddleware` forbidden).
- **Security Headers & Body Limits `[REVISI-F0.3]`:** Set strict CSP (`default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'; worker-src 'self'`), `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, minimal `Permissions-Policy`. Disable `/docs`, `/redoc`, `/openapi.json`, `Server` header, and raw access logs. Enforce streaming upload size limit.
- **FFmpeg Hardening (Offline L2) `[REVISI-F0.3]`:** `-protocol_whitelist file,pipe`, explicit demuxer from magic bytes, reject playlists/concat/text formats, `-nostdin`, timeout, input strictly from staging.
- **No Shell Injection:** MUST prefer `yt-dlp` Python API (`yt_dlp.YoutubeDL`). If any `subprocess` call is ever used, MUST pass an argument list with `shell=False` and `--` before any URL or untrusted argument.
- **Path Traversal Prevention:** API endpoints MUST NOT accept filesystem paths from clients. Serve downloads strictly by server-generated `job_id`, use server-generated filenames, and verify `resolved_path.is_relative_to(downloads_dir.resolve())` plus `.mp3`/`.mp4` extension allowlist.
- **XSS & CSRF:** Render video titles as plain text (`textContent`, never `innerHTML`) and escape all outputs. Enforce same-origin / CSRF protection on state-changing endpoints (`POST`, `DELETE`).
- **No Cookies / No Credentials:** MUST NOT read browser cookies, user profiles, or store credentials.
- **Resource Bounds & TTL:** Enforce max duration, max file size, concurrency limits, timeouts, rate limits, and automatic TTL deletion of completed/failed job files.

## 6. Explicit Prohibitions
Agents MUST NOT:
- Use `shell=True`, `eval()`, or `exec()`.
- Read user browser cookies (`cookiesfrombrowser`) or pass user credentials.
- Log full URLs, query parameters, or raw user inputs in persistent logs.
- Bind the web server to `0.0.0.0` by default, enable `share=True`, or use Tailscale Funnel / public tunnels `[REVISI-F0.2]`.
- Trust Tailscale identity headers (`Tailscale-User-Login`) without an approved ADR `[REVISI-F0.2]`.
- Introduce paid dependencies, paid proxies, paid domains, or cloud-hosted download engines `[REVISI-F0.2]`.
- Add dependencies to `pyproject.toml` without written justification and hash/version pinning plan.
- Invent library APIs, CLI flags, or version numbers (mark `NEEDS VERIFICATION` and explain how to verify).

## 7. Definition of Done (Per Task)
A task is complete ONLY when:
1. All existing and new `pytest` tests pass (`uv run --no-sync pytest -v`), including negative security tests.
2. `ruff check src tests` and `mypy src/unduhin` pass with zero errors.
3. Security checklist items relevant to the change are verified (no `shell=True`, no `0.0.0.0`, path containment, URL validation, no telemetry).
4. Relevant docs (`docs/ARSITEKTUR.md`, `docs/DESIGN.md`, `README.md`) are updated to match actual code.

## 8. Agent Workflow Rules
- **Phased Execution:** Work strictly phase-by-phase as defined in `docs/ARSITEKTUR.md` §17. STOP at every `GATE` and wait for explicit human approval before starting the next phase.
- **Minimal Diffs & Existing Decisions:** Do not overwrite existing `docs/DESIGN.md` decisions silently; mark any proposed change as `[PROPOSED]`.
- **Ask When Uncertain:** If requirements, library APIs, or security trade-offs are ambiguous, stop and ask instead of guessing.
