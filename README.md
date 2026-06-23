# Xyan

A personal local coding agent built as a Rust 2024 workspace. The first usable path is `xyan exec`, backed by Ollama running on `http://localhost:11434`.

## Workspace

- `xyan-cli` in `crates/cli`: command-line entrypoint and launch modes.
- `xyan-core` in `crates/core`: conversation state and agent loop.
- `xyan-llm` in `crates/llm`: provider trait, model events, and Ollama streaming adapter.
- `xyan-tools` in `crates/tools`: read-only and approval-gated tool primitives.
- `xyan-state` in `crates/state`: SQLite schema and persistence helpers.
- `xyan-memory` in `crates/memory`: higher-level agent recall primitives.
- `xyan-config` in `crates/config`: TOML config loading and precedence.
- `xyan-tui` in `crates/tui`: initial terminal UI shell.

## Usage

Install Ollama separately and make sure the target model is available:

```bash
ollama pull qwen2.5-coder:7b
```

Run a non-interactive prompt:

```bash
cargo run -p xyan-cli -- exec "summarize this repo"
```

Start the TUI shell:

```bash
cargo run -p xyan-cli
```

Show the global config path:

```bash
cargo run -p xyan-cli -- config path
```

## Config

Global config lives at `~/.xyan/config.toml`. Workspace overrides live at `.xyan/config.toml`.

```toml
model = "qwen2.5-coder:7b"
ollama_base_url = "http://localhost:11434"
approval_mode = "prompt"
max_context_bytes = 120000
shell_timeout_seconds = 60
```

Model precedence:

1. CLI `--model`
2. config file
3. `OLLAMA_MODEL`
4. `qwen2.5-coder:7b`

## Development

```bash
just fmt
just test
just run
```
