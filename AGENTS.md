# AGENTS.md — Xyan CLI

## Project Overview

Xyan is a personal local AI coding agent built as a Rust 2024 workspace. It uses a terminal TUI (ratatui + crossterm) with llama.cpp as the local model backend. Every mutating action (file writes, shell commands) requires explicit user approval.

**Reference codebase (not a fork):** `/Users/zefang/Documents/resources/codex` — Codex's Rust stack inspired the architecture, but Xyan is a standalone project.

## Architecture

```
xyan/
├── Cargo.toml          # workspace root (resolver = "3", edition = "2024")
├── justfile            # fmt, test, run, install-local
├── config/default.toml # shipped default config
├── prompts/
│   ├── system.md       # system prompt for the agent
│   └── tool_planning.md
├── crates/
│   ├── cli/            # xyan-cli — binary "xyan", CLI parsing, launch modes
│   ├── config/         # xyan-config — TOML config loading, precedence, paths
│   ├── core/           # xyan-core — agent loop, ModelProvider trait, types
│   ├── llm/            # xyan-llm — llama.cpp streaming provider
│   ├── tools/          # xyan-tools — tool primitives, safety, approval types
│   ├── state/          # xyan-state — SQLite schema, migrations, persistence
│   ├── memory/         # xyan-memory — higher-level agent recall
│   └── tui/            # xyan-tui — ratatui terminal UI shell
└── tests/
```

### Dependency Direction

```
xyan-cli    -> xyan-core, xyan-tui, xyan-llm, xyan-state, xyan-config
xyan-tui    -> xyan-core
xyan-core   -> xyan-llm, xyan-tools, xyan-state, xyan-memory, xyan-config
xyan-memory -> xyan-state
xyan-state  -> standalone
xyan-tools  -> standalone
xyan-llm    -> xyan-core (for trait/types only)
xyan-config -> standalone
```

### Key Dependencies

tokio, clap, ratatui, crossterm, reqwest, serde/serde_json, toml, sqlx (SQLite), tracing, anyhow, thiserror, ignore, walkdir, similar, uuid, chrono, textwrap, unicode-width, wiremock

## Key Design Decisions

1. **No native tool-calling in v1.** The model returns plain text. Tool execution is driven by the agent loop's heuristics and explicit command syntax — not by the model's tool-calling API. Keep the provider abstraction ready for it later.

2. **All mutating actions require approval.** Read-only tools execute immediately. `WorkspaceWrite` and `ShellCommand` tools produce an `ApprovalRequest` and block until the user decides.

3. **Workspace path containment.** File writes must target paths inside the active workspace root (canonicalized, prefix-checked). No writes outside.

4. **Shell commands** run via `/bin/zsh -lc` with the workspace as cwd, bounded output capture, 60s default timeout, and stdout/stderr truncation.

5. **Config precedence:** CLI flags > workspace `.xyan/config.toml` > global `~/.xyan/config.toml` > `XYAN_MODEL` env > hardcoded fallback.

6. **Crate naming:** short directory names under `crates/`, but Cargo package names prefixed with `xyan-` so build output and future publishing are unambiguous.

7. **v1 is macOS-first.** Unix shell assumptions are fine. No Windows support required yet.

8. **No MCP, web browsing, plugin system, app server, or OS sandboxing in v1.**

## Development Commands

```bash
just fmt           # cargo fmt --all
just test          # cargo test --workspace
just run           # cargo run -p xyan-cli
just install-local # cargo install --path crates/cli
```

## CLI

```bash
xyan                          # launch TUI
xyan exec "<prompt>"          # non-interactive single-turn
xyan resume <session-id>      # resume a saved session
xyan sessions                 # list saved sessions
xyan config path              # print global config path
```

## Config

```toml
# ~/.xyan/config.toml or .xyan/config.toml
model = "qwen2.5-coder:7b"
llama_base_url = "http://localhost:8080"
approval_mode = "prompt"
max_context_bytes = 120000
shell_timeout_seconds = 60
```

Model selection order: CLI `--model` → config file → `XYAN_MODEL` env → `qwen2.5-coder:7b`.

## External Resources

When building features, check the following external resources first. Prefer open-source references when possible.

Codex source code: `/Users/zefang/Documents/resources/codex` (License: Apache-2.0)
Claude code source code: `/Users/zefang/Documents/resources/claude-code` (License: Anthropic Commercial Terms of Service)
Hermes source code: `/Users/zefang/Documents/resources/hermes-agent` (License: MIT)
OpenCode: `/Users/zefang/Documents/resources/opencode` (License: MIT)
Kimi CLI: `/Users/zefang/Documents/resources/kimi-cli` (License: Apache-2.0)
Gemini CLI: `/Users/zefang/Documents/resources/gemini-cli` (License: Apache-2.0)
Aider: `/Users/zefang/Documents/resources/aider` (License: Apache-2.0)
