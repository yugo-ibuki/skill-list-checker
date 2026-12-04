use std::{fs, path::Path};

use tempfile::tempdir;

fn write(root: &Path, path: &str, contents: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

#[test]
fn cli_filters_agents_and_respects_config_path_overrides() {
    use std::process::Command;

    let home = tempdir().unwrap();
    let root = home.path();
    write(
        root,
        "alternate/.agents/skills/gemini-only/SKILL.md",
        "# gemini",
    );
    write(
        root,
        "alternate/.gemini/skills/another/SKILL.md",
        "# another",
    );
    write(root, ".agents/skills/not-for-gemini/SKILL.md", "# unused");
    let output = Command::new(env!("CARGO_BIN_EXE_skill-list-checker"))
        .args(["list", "--agent", "gemini", "--json"])
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("GEMINI_CLI_HOME", root.join("alternate"))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 1);
    assert_eq!(json[0]["agent"], "gemini");
    let skills = json[0]["skills"].as_array().unwrap();
    assert_eq!(skills.len(), 2);
    assert_eq!(skills[0]["name"], "another");
    assert_eq!(skills[1]["name"], "gemini-only");
}

#[test]
fn cli_groups_shared_roots_and_formats_relative_paths_without_changing_json() {
    let home = tempdir().unwrap();
    let root = home.path();
    write(root, ".codex/skills/example/SKILL.md", "# example");
    write(
        root,
        ".claude/skills/wide/SKILL.md",
        "---\nname: 日本語名\n---\n",
    );
    write(root, ".agents/skills/shared/SKILL.md", "# shared");
    write(
        root,
        ".agents/skills/category/deep/SKILL.md",
        "# only Codex scans recursively",
    );
    let run = |args: &[&str]| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_skill-list-checker"))
            .arg("list")
            .args(args)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("CODEX_HOME", root.join(".codex"))
            .env("CLAUDE_CONFIG_DIR", root.join(".claude"))
            .env("GEMINI_CLI_HOME", root)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };

    let colored = run(&["--color", "always"]);
    for text in [
        "\x1b[36mCodex\x1b[0m",
        "\x1b[33mClaude Code\x1b[0m",
        "\x1b[35mGemini CLI\x1b[0m",
        "\x1b[36mexample\x1b[0m",
    ] {
        assert!(colored.contains(text));
    }
    let plain = run(&[]);
    assert!(!plain.contains('\x1b'));
    let shared_root = root.join(".agents/skills");
    assert_eq!(plain.matches(shared_root.to_str().unwrap()).count(), 1);
    assert!(plain.contains(&format!(
        "Codex / Gemini CLI (2 skills)  {}",
        shared_root.display()
    )));
    assert_eq!(plain.matches("shared/SKILL.md").count(), 1);
    assert!(plain.contains("  deep      category/deep/SKILL.md  [Codex]"));
    assert!(plain.contains("  example   example/SKILL.md"));
    assert!(plain.contains("  日本語名  wide/SKILL.md"));
    assert!(!run(&["--color", "never"]).contains('\x1b'));
    let json = run(&["--color", "always", "--json"]);
    assert!(!json.contains('\x1b'));
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let shared_path = shared_root.join("shared/SKILL.md");
    for index in [0, 2] {
        assert!(
            json[index]["skills"]
                .as_array()
                .unwrap()
                .iter()
                .any(|skill| { skill["path"].as_str() == shared_path.to_str() })
        );
    }
}
