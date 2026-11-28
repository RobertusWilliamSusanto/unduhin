"""Thin localhost-only FastAPI web adapter for unduhin Web Edition."""

from __future__ import annotations

from unduhin.web.app import create_app, run_web_server
from unduhin.web.security import WebSecurityConfig

__all__ = ["WebSecurityConfig", "create_app", "run_web_server"]
