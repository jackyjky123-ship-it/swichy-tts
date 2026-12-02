from __future__ import annotations

import asyncio
import json
import subprocess
import sys
from pathlib import Path
from unittest.mock import MagicMock

import aiohttp
import pytest
from edge_tts import exceptions as edge_exceptions

import main as helper_main

HELPER_SCRIPT = Path(__file__).resolve().parent / "main.py"


def test_spawn_and_health_handshake():
    proc = subprocess.Popen(
        [sys.executable, str(HELPER_SCRIPT)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    )
    try:
        assert proc.stdin is not None
        assert proc.stdout is not None
        proc.stdin.write(json.dumps({"id": "h1", "op": "health"}) + "\n")
        proc.stdin.flush()
        line = proc.stdout.readline()
        resp = json.loads(line)
        assert resp["id"] == "h1"
        assert resp["ok"] is True
        assert resp["helper_version"] == helper_main.HELPER_VERSION
        assert resp["edge_tts_version"]
    finally:
        if proc.stdin:
            proc.stdin.close()
        proc.wait(timeout=5)


@pytest.mark.asyncio
async def test_large_khmer_stdin_payload(tmp_path, monkeypatch):
    khmer_sentence = "សួស្តី! នេះជាការសាកល្បងអក្សរខ្មែរដ៏វែងសម្រាប់ប្រព័ន្ធបម្លែងអត្ថបទទៅជាសំឡេង។ "
    long_text = khmer_sentence * 75  # > 5,000 characters
    assert len(long_text) > 5000

    captured = {}

    class FakeCommunicate:
        def __init__(self, text, voice, rate, pitch, volume):
            captured["text"] = text
            captured["voice"] = voice
            captured["rate"] = rate
            captured["pitch"] = pitch
            captured["volume"] = volume

        async def save(self, path):
            Path(path).write_bytes(b"ID3_FAKE_MP3_BYTES_" + b"\x00" * 64)

    monkeypatch.setattr(helper_main.edge_tts, "Communicate", FakeCommunicate)

    out_file = tmp_path / "khmer_long.mp3"
    resp = await helper_main.dispatch(
        {
            "id": "k1",
            "op": "synthesize",
            "text": long_text,
            "voice": "km-KH-SreymomNeural",
            "rate": "+0%",
            "pitch": "+0Hz",
            "volume": "+0%",
            "output_path": str(out_file),
        }
    )
    assert resp["ok"] is True
    assert resp["bytes"] > 0
    assert out_file.exists()
    assert captured["text"] == long_text
    assert captured["voice"] == "km-KH-SreymomNeural"


@pytest.mark.asyncio
async def test_error_mapping_no_audio_and_blocked(tmp_path, monkeypatch):
    no_audio_cls = getattr(edge_exceptions, "NoAudioReceived", Exception)

    class FailNoAudio:
        def __init__(self, **kwargs):
            pass

        async def save(self, path):
            raise no_audio_cls("No audio received")

    monkeypatch.setattr(helper_main.edge_tts, "Communicate", FailNoAudio)
    resp = await helper_main.dispatch(
        {
            "id": "e1",
            "op": "synthesize",
            "text": "Hello",
            "output_path": str(tmp_path / "a.mp3"),
        }
    )
    assert resp["ok"] is False
    assert resp["error_kind"] == "no_audio"
    assert not list(tmp_path.glob("*.tmp"))

    class Fail403:
        def __init__(self, **kwargs):
            pass

        async def save(self, path):
            req_info = MagicMock()
            raise aiohttp.ClientResponseError(
                request_info=req_info, history=(), status=403, message="Forbidden"
            )

    monkeypatch.setattr(helper_main.edge_tts, "Communicate", Fail403)
    resp2 = await helper_main.dispatch(
        {
            "id": "e2",
            "op": "synthesize",
            "text": "Hello",
            "output_path": str(tmp_path / "b.mp3"),
        }
    )
    assert resp2["ok"] is False
    assert resp2["error_kind"] == "blocked"


def test_kill_mid_synthesis_leaves_clean_exit(tmp_path):
    proc = subprocess.Popen(
        [sys.executable, str(HELPER_SCRIPT)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    )
    try:
        assert proc.stdin is not None
        assert proc.stdout is not None
        proc.stdin.write(json.dumps({"id": "h1", "op": "health"}) + "\n")
        proc.stdin.flush()
        assert json.loads(proc.stdout.readline())["ok"] is True
        proc.kill()
        code = proc.wait(timeout=5)
        assert code != 0
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)
