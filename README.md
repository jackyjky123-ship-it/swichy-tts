# SWICHY TTS

Desktop text-to-speech studio for **Khmer** and **English** that always generates **two candidate versions (A and B)** so you can audition them side by side, level-matched, and export the better one to MP3 or WAV.

- **Free by default**: Uses Microsoft Edge TTS (`km-KH-PisethNeural`, `km-KH-SreymomNeural`, plus live voice discovery) via an isolated Python sidecar (`edge-tts`).
- **Optional Gemini BYOK**: Bring your own Google AI Studio API key (`gemini-3.8-flash-tts`), stored in the OS keychain, with an honest local Pacific-time (`America/Los_Angeles`) quota counter and expected reset countdown.
- **Local-first**: Keys, history, chunks, and audio files stay on your machine.

## Architecture
- `crates/swichy-core`: Pure-Rust domain engine (chunker, SQLite storage, OS keychain / encrypted Linux vault, Pacific quota tracker, audio concat/loudness/MP3+WAV codecs, Edge sidecar driver, Gemini HTTPS client, generation orchestrator).
- `crates/khmer-eval`: 20-sentence Khmer listening test runner generating paired clips and an HTML scoring sheet.
- `sidecar/edge-helper`: Isolated Python `edge-tts` helper communicating strictly over `stdin`/`stdout` NDJSON.
- `src-tauri`: Thin Tauri 2 desktop shell.
- `src/`: React 19 + TypeScript + Vite UI with bundled `Noto Sans Khmer` and `i18next` (`en` / `km`).

## Development & Verification

### 1. Python Edge Sidecar
```bash
cd sidecar/edge-helper
uv sync
uv run pytest
```

### 2. Rust Core & Eval Harness
```bash
cargo test
```

### 3. Frontend UI
```bash
npm install
npm test
npm run build
```

### 4. Tauri Desktop App (Linux Prerequisites)
On Debian/Ubuntu/Linux Mint, install Tauri 2 system development headers first:
```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libxdo-dev libsecret-1-dev
```
Then build the frozen sidecar and launch Tauri:
```bash
cd sidecar/edge-helper && uv run python build_sidecar.py
cd ../.. && npx tauri dev
```

## Windows-First Clean-Machine Release Gate
1. Freeze `swichy-edge-helper-x86_64-pc-windows-msvc.exe` via `python sidecar/edge-helper/build_sidecar.py`.
2. Build installer with `npx tauri build`.
3. Install on a clean Windows VM with no developer tools; verify launch -> generate -> audition -> export one Khmer and one English MP3 in under 1 minute.
