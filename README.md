# skill-list-checker

[日本語](README.ja.md)

A Rust CLI that lists user-global skills for Codex, Claude Code, Gemini CLI, Pi, Cursor, GitHub Copilot CLI, and OpenCode. It only reads local skill files and never starts an agent or executes a skill. The same discovery logic is also available as a Rust library.

## CLI

```sh
cargo run -- list                        # all agents
cargo run -- list --agent pi             # specific agent
cargo run -- list --agent opencode --json # JSON for other tools

cargo install --path . --locked
skill-list-checker list
```

Valid values for `--agent` are `codex`, `claude`, `gemini`, `pi`, `cursor`, `copilot`, and `opencode`.

Default text output groups skills by search root directory and shows each root once next to the agent names in the group heading. Each row lists the skill name and its path relative to that root. When multiple agents discover the same file, it appears on a single line; if only a subset of the agents in the heading discovered it, their names are appended at the end of the line. On a terminal, agent names and single-agent skill names are color-coded. Disable color with `--color never` or `NO_COLOR=1`, or force color for piped output with `--color always`. JSON output is never colored.

JSON output is always an array regardless of whether `--agent` is specified. Each element contains `agent`, `roots` (search roots), `skills` (name, description, path, and root), and `warnings`. Missing search roots are treated as a normal empty result. Unreadable files or invalid YAML do not abort the scan; listing continues and warnings are returned (printed to `stderr` in text output).

## Search Locations

| Agent | User-global search roots |
| --- | --- |
| Codex | `~/.agents/skills`, `${CODEX_HOME:-~/.codex}/skills` (including legacy layouts) |
| Claude Code | `${CLAUDE_CONFIG_DIR:-~/.claude}/skills` and its `synced` subdirectory |
| Gemini CLI | `${GEMINI_CLI_HOME:-~}/.agents/skills`, `${GEMINI_CLI_HOME:-~}/.gemini/skills` |
| Pi | `${PI_CODING_AGENT_DIR:-~/.pi/agent}/skills`, `~/.agents/skills`, and local files or directories explicitly listed under `skills` in Pi's user `settings.json` |
| Cursor | `~/.cursor/skills`, `~/.agents/skills`, and compatibility paths `~/.claude/skills` and `~/.codex/skills` |
| GitHub Copilot CLI | `${COPILOT_HOME:-~/.copilot}/skills`, `~/.agents/skills` |
| OpenCode | `${XDG_CONFIG_HOME:-~/.config}/opencode/skills`, `~/.agents/skills`, `~/.claude/skills` |

On name collisions, Gemini CLI prefers the shared directory, while Pi and OpenCode prefer whichever root appears first from left to right in the table. Other agents keep skills with the same name from different locations in the list. When a skill omits its name, the parent directory name of the skill file is used. Pi also reads standalone Markdown skills that include a description directly under its dedicated skills directory or when specified in user settings.

This is an inventory of installed files, not a complete reproduction of the skills currently active in each agent. Project-scoped skills, admin/managed settings, plugin or extension skills, built-in agent skills (such as Codex's `.system`), and per-skill enable/disable toggles are out of scope. Pi packages, exclusion patterns in Pi settings, and additional skill sources configured in OpenCode settings are also excluded.

## Rust SDK

The discovery logic lives in the standalone `skill-list-checker-sdk` crate. The CLI uses this SDK as well; output formatting such as colors and JSON lives only in the CLI. To use only the SDK from another Rust project, add it to `Cargo.toml`:

```toml
[dependencies]
skill-list-checker-sdk = { path = "../skill-list-checker/crates/skill-list-checker-sdk" }
```

```rust
use skill_list_checker_sdk::{Agent, ScanConfig, scan_agent, scan_all};

fn main() -> std::io::Result<()> {
    let config = ScanConfig::from_env()?;
    let claude = scan_agent(Agent::Claude, &config);
    println!("Claude Code: {} skills", claude.skills.len());

    for report in scan_all(&config) {
        for warning in report.warnings {
            eprintln!("{}: {}", warning.path.display(), warning.message);
        }
    }
    Ok(())
}
```

`scan_agent` and `scan_all` return `AgentSkills`. Skill names, descriptions, and paths are exposed directly as fields on `Skill`, with no JSON parsing required. Use `ScanConfig::new(home)` to anchor discovery to an explicit home directory without relying on environment variables. Each agent's configuration path can also be overridden individually.

Run `cargo test --workspace` to test both the CLI and the SDK.
