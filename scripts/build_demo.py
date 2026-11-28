"""Build static portfolio demo bundle into dist-demo/ with strict CSP vercel.json."""

from __future__ import annotations

import gzip
import json
import shutil
import sys
from pathlib import Path

CSP_VALUE = (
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


def build_demo(repo_root: Path, out_dir: Path | None = None) -> dict[str, int]:
    """Assemble ``dist-demo/`` from ``demo/`` and shared static CSS/JS without network or deps."""
    target = out_dir or (repo_root / "dist-demo")
    if target.exists():
        shutil.rmtree(target)
    target.mkdir(parents=True, exist_ok=True)

    demo_dir = repo_root / "demo"
    static_dir = repo_root / "src" / "unduhin" / "web" / "static"

    shutil.copy2(demo_dir / "demo.html", target / "index.html")
    shutil.copy2(demo_dir / "mock-api.js", target / "mock-api.js")
    shutil.copy2(static_dir / "style.css", target / "style.css")
    shutil.copy2(static_dir / "status.js", target / "status.js")
    shutil.copy2(static_dir / "icon.svg", target / "icon.svg")

    vercel_cfg = {
        "headers": [
            {
                "source": "/(.*)",
                "headers": [
                    {"key": "Content-Security-Policy", "value": CSP_VALUE},
                    {"key": "X-Frame-Options", "value": "DENY"},
                    {"key": "X-Content-Type-Options", "value": "nosniff"},
                    {"key": "Referrer-Policy", "value": "no-referrer"},
                ],
            }
        ]
    }
    (target / "vercel.json").write_text(json.dumps(vercel_cfg, indent=2) + "\n", encoding="utf-8")

    raw_bytes = sum(f.stat().st_size for f in target.iterdir() if f.is_file())
    gz_bytes = sum(
        len(gzip.compress(f.read_bytes())) for f in target.iterdir() if f.is_file()
    )
    return {"raw_bytes": raw_bytes, "gz_bytes": gz_bytes}


if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    stats = build_demo(root, out)
    print(f"dist-demo built: raw={stats['raw_bytes']} B, gzip={stats['gz_bytes']} B")
