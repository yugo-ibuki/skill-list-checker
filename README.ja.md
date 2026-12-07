# skill-list-checker

[English](README.md)

Codex、Claude Code、Gemini CLI、Pi、Cursor、GitHub Copilot CLI、OpenCode のユーザーグローバルなスキルを一覧表示する Rust 製 CLI です。ローカルのスキルファイルを読み取るだけで、エージェントやスキルは実行しません。同じ検出処理は Rust ライブラリとしても利用できます。

## CLI

```sh
cargo run -- list                        # 全エージェント
cargo run -- list --agent pi             # エージェントを指定
cargo run -- list --agent opencode --json # 他ツール向けの JSON

cargo install --path . --locked
skill-list-checker list
```

`--agent` に指定できる値は `codex`、`claude`、`gemini`、`pi`、`cursor`、`copilot`、`opencode` です。

通常出力はスキルの探索元ディレクトリごとにまとめ、見出しのエージェント名の右に探索元を一度だけ表示します。各行にはスキル名と探索元からの相対パスを表示します。複数のエージェントが同じファイルを見つけた場合は一行にまとめ、見出しの一部のエージェントだけが見つけた場合は行末にその名前を表示します。ターミナルではエージェント名と単一エージェントのスキル名を色分けします。`--color never` または `NO_COLOR=1` で無効にでき、`--color always` でパイプ出力にも色を付けられます。JSON には色を付けません。

JSON は `--agent` の指定有無にかかわらず配列で、各要素には `agent`、`roots`（探索先）、`skills`（名前、説明、パス、探索元）、`warnings` が含まれます。探索先が存在しない場合は正常な空結果です。読み取れないファイルや不正な YAML があっても一覧取得は続け、警告を返します（通常出力では標準エラー）。

## 探索先

| エージェント | ユーザーグローバルの探索先 |
| --- | --- |
| Codex | `~/.agents/skills`、`${CODEX_HOME:-~/.codex}/skills`（旧形式も対象） |
| Claude Code | `${CLAUDE_CONFIG_DIR:-~/.claude}/skills` とその `synced` 配下 |
| Gemini CLI | `${GEMINI_CLI_HOME:-~}/.agents/skills`、`${GEMINI_CLI_HOME:-~}/.gemini/skills` |
| Pi | `${PI_CODING_AGENT_DIR:-~/.pi/agent}/skills`、`~/.agents/skills`、Pi のユーザー `settings.json` の `skills` に個別指定したローカルファイル・ディレクトリ |
| Cursor | `~/.cursor/skills`、`~/.agents/skills`、互換パスの `~/.claude/skills` と `~/.codex/skills` |
| GitHub Copilot CLI | `${COPILOT_HOME:-~/.copilot}/skills`、`~/.agents/skills` |
| OpenCode | `${XDG_CONFIG_HOME:-~/.config}/opencode/skills`、`~/.agents/skills`、`~/.claude/skills` |

同名が衝突した場合、Gemini CLI では共有ディレクトリを、Pi と OpenCode では表の左から先に見つかるものを優先します。ほかのエージェントは別の場所にある同名スキルも一覧に残します。名前が省略された場合はスキルファイルの親ディレクトリ名を使います。Pi は専用ディレクトリ直下やユーザー設定で指定された、説明付きの単独 Markdown スキルも読み取ります。

これはインストール済みファイルの一覧であり、各エージェントで現在有効なスキルの完全な再現ではありません。プロジェクト、管理者設定、プラグイン・拡張機能のスキル、エージェント組み込みのスキル（Codex の `.system` など）、個別の有効・無効設定は対象外です。Pi のパッケージや設定の除外パターン、および OpenCode の設定から追加されたスキルソースも対象外です。

## Rust SDK

検出処理は独立した `skill-list-checker-sdk` クレートにあります。CLI もこの SDK を使っており、色や JSON などの出力処理は CLI 側だけにあります。別の Rust プロジェクトから SDK のみを使う場合は `Cargo.toml` に追加します。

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

`scan_agent` / `scan_all` は `AgentSkills` を返します。スキル名・説明・パスは `Skill` のフィールドとして取得でき、JSON のパースは不要です。`ScanConfig::new(home)` を使うと、環境変数に依存せず任意のホームディレクトリを起点にできます。各エージェントの設定先も個別に差し替えられます。

CLI と SDK の両方をテストするには `cargo test --workspace` を実行します。
