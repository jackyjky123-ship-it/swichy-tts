#!/usr/bin/env python3
"""Build a standalone PyInstaller executable for Tauri's externalBin sidecar."""

from __future__ import annotations

import platform
import shutil
import subprocess
import sys
from pathlib import Path


def detect_target_triple() -> str:
    machine = platform.machine().lower()
    system = platform.system().lower()
    if system == "windows":
        arch = "aarch64" if "arm" in machine or "aarch64" in machine else "x86_64"
        return f"{arch}-pc-windows-msvc"
    if system == "darwin":
        arch = "aarch64" if "arm" in machine or "aarch64" in machine else "x86_64"
        return f"{arch}-apple-darwin"
    arch = "aarch64" if "aarch64" in machine or "arm64" in machine else "x86_64"
    return f"{arch}-unknown-linux-gnu"


def main() -> int:
    here = Path(__file__).resolve().parent
    repo_root = here.parent.parent
    binaries_dir = repo_root / "src-tauri" / "binaries"
    binaries_dir.mkdir(parents=True, exist_ok=True)

    triple = detect_target_triple()
    ext = ".exe" if platform.system().lower() == "windows" else ""
    out_name = f"swichy-edge-helper-{triple}{ext}"

    cmd = [
        sys.executable,
        "-m",
        "PyInstaller",
        "--onefile",
        "--clean",
        "--noconfirm",
        "--name",
        f"swichy-edge-helper-{triple}",
        "--collect-data",
        "certifi",
        "--copy-metadata",
        "edge-tts",
        str(here / "main.py"),
    ]
    print("Running:", " ".join(cmd))
    subprocess.check_call(cmd, cwd=str(here))

    built = here / "dist" / out_name
    target = binaries_dir / out_name
    shutil.copy2(built, target)
    print(f"Copied sidecar binary to {target}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
