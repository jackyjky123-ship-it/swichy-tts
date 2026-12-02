# Third-Party Licenses & Notices

SWICHY TTS is a local-first desktop application. This document lists third-party software and font assets bundled with or invoked by SWICHY TTS.

## 1. edge-tts (Isolated Sidecar Process)
- **License**: `LGPL-3.0-only AND MIT` (dual-licensed / combined notices per upstream)
- **Source**:
  - PyPI: https://pypi.org/project/edge-tts/
  - Repository: https://github.com/rany2/edge-tts
- **Integration Boundary**: `edge-tts` is executed strictly as a standalone, replaceable helper executable (`swichy-edge-helper`) communicating over `stdin`/`stdout` NDJSON. Users may swap or upgrade `swichy-edge-helper` independently of the main application binary.
- **Service Note**: `edge-tts` accesses Microsoft's online Edge TTS service, which is an unofficial third-party route with no Microsoft SLA or third-party endorsement.

## 2. Noto Sans Khmer
- **License**: SIL Open Font License, Version 1.1 (OFL-1.1)
- **Source**: https://fonts.google.com/specimen/Noto+Sans+Khmer (via `@fontsource/noto-sans-khmer`)
- **Summary**: Bundled so Khmer glyph shaping, consonant stacks, and diacritics render consistently across Windows, macOS, and Linux.

## 3. Rust & Audio Dependencies
- `rusqlite` (MIT) with bundled SQLite (Public Domain)
- `reqwest` / `rustls` (MIT / Apache-2.0)
- `symphonia` (MPL-2.0) — pure-Rust MP3/WAV/PCM decoding
- `hound` (Apache-2.0) — pure-Rust WAV reading and writing
- `oxideav-mp3` (MIT) / `rusty_mp3` (Apache-2.0) — pure-Rust MP3 encoding (no `libmp3lame` LGPL C linkage)
- `tauri` (MIT / Apache-2.0)
- `keyring`, `argon2`, `chacha20poly1305` (MIT / Apache-2.0)

## 4. Frontend Dependencies
- `react`, `react-dom` (MIT)
- `i18next`, `react-i18next` (MIT)
- `lucide-react` (ISC)
