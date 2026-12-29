"""Optional Python-to-Rust bridge for `unified-ledger-rs`.

Detects a pre-built release/debug binary in `rust/target/` or on `PATH` and
exposes high-speed native benchmark execution with graceful fallback.
"""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path

_REPO_ROOT = Path(__file__).resolve().parent.parent


def find_rust_binary() -> Path | None:
    """Locate the compiled `unified-ledger-rs` binary if available."""
    exe_names = ("unified-ledger-rs.exe", "unified-ledger-rs") if os.name == "nt" else ("unified-ledger-rs",)
    for profile in ("release", "debug"):
        for name in exe_names:
            cand = _REPO_ROOT / "rust" / "target" / profile / name
            if cand.is_file():
                return cand
    for name in exe_names:
        found = shutil.which(name)
        if found:
            return Path(found)
    return None


def is_rust_available() -> bool:
    return find_rust_binary() is not None


def run_rust_benchmark(txs: int = 20_000) -> str:
    """Run the native Rust settlement benchmark and return its summary line."""
    binary = find_rust_binary()
    if binary is None:
        raise FileNotFoundError(
            "unified-ledger-rs binary not found; build it with `cargo build --release --manifest-path rust/Cargo.toml`"
        )
    proc = subprocess.run(
        [str(binary), "--txs", str(txs)],
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    return proc.stdout.strip()
