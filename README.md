# ducklingAI Bar

**Your AI. Your Device. Your Privacy.**

**ducklingAI Bar** is the native quick-access AI interface of **ducklingOS**, built in Rust with Iced 0.13 to match the ducklingOS Obsidian & Light design language.

## Key Principles

- **100% Local**: Communicates exclusively with `ducklingAI Services` over loopback (`127.0.0.1` / `localhost` / `::1`). Non-local URLs are rejected.
- **No Cloud Fallback**: Never falls back to external AI providers, never sends telemetry, and never persists conversation history.
- **No Unconsented Downloads**: On first launch, if `Max-1-Small` (4B local model) is not installed, the Bar explains what it is and asks for explicit consent before installing — or lets you dismiss and use ducklingOS without AI.
- **No Model, No Inference**: AI requests are blocked unless `ducklingAI Services` is reachable and `Max-1-Small` is installed and ready.

## Shortcuts & Navigation

| Shortcut | Action |
| :--- | :--- |
| `Alt + Space` | Toggle ducklingAI Bar globally |
| `Enter` | Submit current request |
| `Esc` | Close / hide the Bar |
| `Ctrl + L` | Clear current conversation |
| `Ctrl + R` | Regenerate last response |
| `Ctrl + Shift + C` | Copy last response |

## Architecture

- `src/main.rs` — CLI flags (`--daemon`, `--toggle`, `--show`, `--hide`) and frameless floating window setup.
- `src/ipc.rs` — Local IPC (`$XDG_RUNTIME_DIR/ducklingai-bar.sock` on Linux, loopback TCP on Windows) for instant `Alt+Space` toggling when running with `--daemon`.
- `src/service/mod.rs` — Exclusive `ducklingAI Services` HTTP/SSE client (`GET /health`, `GET /v1/models/max-1-small`, `POST /v1/models/install`, `POST /v1/chat/completions`).
- `src/markdown.rs` — Streaming-safe Markdown renderer with syntax-highlighted code blocks and per-block copy buttons.
- `src/theme.rs` — ducklingOS Obsidian & Light themes, auto-detected from `~/.config/kdeglobals`.
- `scripts/setup-shortcut.sh` — Registers `Alt + Space` in KDE Plasma 6 and resolves KRunner's `Alt + Space` conflict.

## Building & Packaging

```bash
cargo build --release
```

For Arch Linux / ducklingOS packaging, see `PKGBUILD`.
