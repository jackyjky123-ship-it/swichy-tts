#!/usr/bin/env python3
"""Isolated NDJSON stdin/stdout helper for Microsoft Edge TTS.

All user text arrives strictly via UTF-8 JSON on stdin (never CLI args).
All responses are written as single-line JSON on stdout; diagnostics go to stderr.
"""

from __future__ import annotations

import asyncio
import importlib.metadata
import json
import os
import sys
import tempfile
from pathlib import Path
from typing import Any, Dict

import aiohttp
import edge_tts
from edge_tts import exceptions as edge_exceptions

HELPER_VERSION = "0.1.0"


def get_edge_tts_version() -> str:
    try:
        return importlib.metadata.version("edge-tts")
    except Exception:
        return getattr(edge_tts, "__version__", "unknown")


def write_response(payload: Dict[str, Any]) -> None:
    line = json.dumps(payload, ensure_ascii=False)
    sys.stdout.write(line + "\n")
    sys.stdout.flush()


def classify_exception(exc: Exception) -> tuple[str, str]:
    no_audio_cls = getattr(edge_exceptions, "NoAudioReceived", None)
    if no_audio_cls is not None and isinstance(exc, no_audio_cls):
        return (
            "no_audio",
            "Edge TTS returned no audio for this text and voice.",
        )

    if isinstance(exc, aiohttp.ClientResponseError):
        if exc.status in (401, 403):
            return (
                "blocked",
                f"Edge TTS service rejected the request (HTTP {exc.status}).",
            )
        if exc.status == 429:
            return (
                "network",
                "Edge TTS rate limited the connection (HTTP 429).",
            )
        return ("network", f"Edge TTS HTTP error ({exc.status}).")

    if isinstance(
        exc,
        (
            aiohttp.ClientError,
            asyncio.TimeoutError,
            TimeoutError,
            OSError,
            ConnectionError,
        ),
    ):
        return ("network", f"Network error talking to Edge TTS: {exc}")

    return ("other", f"Edge TTS error: {exc}")


async def handle_health(req_id: str | None) -> Dict[str, Any]:
    return {
        "id": req_id,
        "ok": True,
        "helper_version": HELPER_VERSION,
        "edge_tts_version": get_edge_tts_version(),
    }


async def handle_list_voices(req_id: str | None) -> Dict[str, Any]:
    voices_raw = await edge_tts.list_voices()
    voices = []
    for v in voices_raw:
        short_name = v.get("ShortName") or v.get("Name") or ""
        locale = v.get("Locale") or ""
        friendly = v.get("FriendlyName") or short_name
        gender = v.get("Gender") or "Unknown"
        voices.append(
            {
                "id": short_name,
                "name": friendly,
                "locale": locale,
                "gender": gender,
            }
        )
    return {
        "id": req_id,
        "ok": True,
        "voices": voices,
    }


async def handle_synthesize(req: Dict[str, Any]) -> Dict[str, Any]:
    req_id = req.get("id")
    text = req.get("text", "")
    voice = req.get("voice", "km-KH-SreymomNeural")
    rate = req.get("rate", "+0%")
    pitch = req.get("pitch", "+0Hz")
    volume = req.get("volume", "+0%")
    output_path_raw = req.get("output_path")

    if not text or not isinstance(text, str):
        return {
            "id": req_id,
            "ok": False,
            "error_kind": "other",
            "message": "Text must be a non-empty string.",
        }
    if not output_path_raw or not isinstance(output_path_raw, str):
        return {
            "id": req_id,
            "ok": False,
            "error_kind": "other",
            "message": "output_path is required.",
        }

    output_path = Path(output_path_raw)
    output_path.parent.mkdir(parents=True, exist_ok=True)

    # Write to a temp file in the target directory then atomically replace
    fd, tmp_name = tempfile.mkstemp(
        prefix=".swichy_edge_", suffix=".mp3.tmp", dir=str(output_path.parent)
    )
    os.close(fd)
    tmp_path = Path(tmp_name)
    try:
        communicate = edge_tts.Communicate(
            text=text,
            voice=voice,
            rate=rate,
            pitch=pitch,
            volume=volume,
        )
        await communicate.save(str(tmp_path))
        size = tmp_path.stat().st_size if tmp_path.exists() else 0
        if size == 0:
            tmp_path.unlink(missing_ok=True)
            return {
                "id": req_id,
                "ok": False,
                "error_kind": "no_audio",
                "message": "Edge TTS produced an empty audio file.",
            }
        os.replace(tmp_path, output_path)
        return {
            "id": req_id,
            "ok": True,
            "bytes": size,
            "output_path": str(output_path),
        }
    except Exception:
        tmp_path.unlink(missing_ok=True)
        raise


async def dispatch(req: Dict[str, Any]) -> Dict[str, Any]:
    req_id = req.get("id")
    op = req.get("op")
    try:
        if op == "health":
            return await handle_health(req_id)
        if op == "list_voices":
            return await handle_list_voices(req_id)
        if op == "synthesize":
            return await handle_synthesize(req)
        return {
            "id": req_id,
            "ok": False,
            "error_kind": "other",
            "message": f"Unknown operation: {op}",
        }
    except Exception as exc:
        kind, msg = classify_exception(exc)
        print(f"[swichy-edge-helper] {kind}: {exc}", file=sys.stderr, flush=True)
        return {
            "id": req_id,
            "ok": False,
            "error_kind": kind,
            "message": msg,
        }


async def main_loop() -> int:
    # Ensure UTF-8 streams across Windows & Unix
    if hasattr(sys.stdin, "reconfigure"):
        sys.stdin.reconfigure(encoding="utf-8")
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")

    loop = asyncio.get_running_loop()
    while True:
        raw_line = await loop.run_in_executor(None, sys.stdin.readline)
        if not raw_line:
            break
        line = raw_line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except json.JSONDecodeError as exc:
            write_response(
                {
                    "id": None,
                    "ok": False,
                    "error_kind": "other",
                    "message": f"Invalid JSON request: {exc}",
                }
            )
            continue

        resp = await dispatch(req)
        write_response(resp)

    return 0


if __name__ == "__main__":
    raise SystemExit(asyncio.run(main_loop()))
