"""Optional Python-to-Rust bridge for `unified-ledger-rs`.

Detects a pre-built release/debug binary in `rust/target/` or on `PATH` and
exposes high-speed native benchmark execution with graceful fallback.
"""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

_REPO_ROOT = Path(__file__).resolve().parent.parent


def find_rust_binary() -> Path | None:
    """Locate the compiled `unified-ledger-rs` binary if available."""
    for rel in ("rust/target/release/unified-ledger-rs", "rust/target/debug/unified-ledger-rs"):
        cand = _REPO_ROOT / rel
        if cand.is_file():
            return cand
    found = shutil.which("unified-ledger-rs")
    return Path(found) if found else None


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
    )
    return proc.stdout.strip()
