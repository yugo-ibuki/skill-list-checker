use std::{fs, path::Path};

use skill_list_checker_sdk::{Agent, AgentSkills, ScanConfig, scan_agent, scan_all};
use tempfile::tempdir;

fn write(root: &Path, path: &str, contents: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

fn names(report: &AgentSkills) -> Vec<&str> {
    report
        .skills
        .iter()
        .map(|skill| skill.name.as_str())
        .collect()
}

#[test]
fn discovers_only_user_global_skills_by_agent() {
    let home = tempdir().unwrap();
    let root = home.path();
    let shared = "\u{feff}---\r\nname: 'shared'\r\ndescription: >-\r\n  first line\r\n  second line\r\n---\r\n# body\r\n";
    write(root, ".agents/skills/a/SKILL.md", shared);
    write(root, ".codex/skills/group/legacy/SKILL.md", "# legacy");
    write(root, ".codex/skills/.system/builtin/SKILL.md", "# builtin");
    write(root, ".claude/skills/personal/SKILL.md", "# personal");
    write(root, ".claude/skills/synced/extra/SKILL.md", "# synced");
    write(root, ".claude/skills/.trash/trashed/SKILL.md", "# trash");
    write(
        root,
        ".gemini/skills/alias/SKILL.md",
        "---\nname: shared\n---\n",
    );
    write(root, ".gemini/skills/unique/SKILL.md", "# unique");
    write(root, ".gemini/skills/group/nested/SKILL.md", "# nested");
    write(
        root,
        "project/.agents/skills/project-only/SKILL.md",
        "# project",
    );

    let reports = scan_all(&ScanConfig::new(root));
    assert_eq!(
        reports.iter().map(|r| r.agent).collect::<Vec<_>>(),
        Agent::ALL
    );
    assert!(reports.iter().all(|r| r.warnings.is_empty()));
    assert_eq!(names(&reports[0]), ["legacy", "shared"]);
    assert_eq!(names(&reports[1]), ["extra", "personal"]);
    assert_eq!(names(&reports[2]), ["shared", "unique"]);
    let gemini_shared = &reports[2].skills[0];
    assert_eq!(gemini_shared.path, root.join(".agents/skills/a/SKILL.md"));
    assert_eq!(
        gemini_shared.description.as_deref(),
        Some("first line second line")
    );
}

#[test]
fn missing_roots_are_empty_and_bad_metadata_does_not_stop_discovery() {
    let home = tempdir().unwrap();
    let mut config = ScanConfig::new(home.path());
    config.claude_config_dir = home.path().join("custom-claude");
    let before = scan_agent(Agent::Claude, &config);
    assert!(before.skills.is_empty() && before.warnings.is_empty());

    let root = &config.claude_config_dir;
    write(root, "skills/bad/SKILL.md", "---\nname: [broken\n---\n");
    write(root, "skills/unclosed/SKILL.md", "---\nname: unclosed\n");
    write(
        root,
        "skills/good/SKILL.md",
        "---\ndescription: only a description\n---\n",
    );
    write(root, "skills/ignore/README.md", "not a skill");
    let report = scan_agent(Agent::Claude, &config);
    assert_eq!(names(&report), ["good"]);
    assert_eq!(report.warnings.len(), 2);
    assert_eq!(report.warnings[0].path, root.join("skills/bad/SKILL.md"));
}

#[test]
fn discovers_pi_defaults_and_explicit_user_settings() {
    let home = tempdir().unwrap();
    let root = home.path();
    let mut config = ScanConfig::new(root);
    config.pi_agent_dir = root.join("pi-profile");
    write(
        root,
        "pi-profile/settings.json",
        r#"{"skills":["extras", "~/external/single.md", "!skills/**", "missing"]}"#,
    );
    write(
        root,
        "pi-profile/skills/group/native/SKILL.md",
        "---\nname: native\n---\n",
    );
    write(
        root,
        "pi-profile/skills/group/native/assets/not-a-skill/SKILL.md",
        "# embedded",
    );
    write(
        root,
        "pi-profile/skills/standalone.md",
        "---\nname: standalone\ndescription: a skill\n---\n",
    );
    write(root, "pi-profile/skills/README.md", "# overview");
    write(root, "pi-profile/extras/extra/SKILL.md", "# extra");
    write(
        root,
        "external/single.md",
        "---\nname: single\ndescription: a skill\n---\n",
    );
    write(
        root,
        "external/other/SKILL.md",
        "# not explicitly configured",
    );
    write(root, ".agents/skills/shared/SKILL.md", "# shared");
    write(
        root,
        ".agents/skills/native-alias/SKILL.md",
        "---\nname: native\n---\n",
    );

    let report = scan_agent(Agent::Pi, &config);
    assert_eq!(
        names(&report),
        ["extra", "native", "shared", "single", "standalone"]
    );
    assert_eq!(report.skills[1].root, root.join("pi-profile/skills"));
    assert_eq!(report.skills[3].root, root.join("external"));
    assert_eq!(report.warnings.len(), 1);
    assert_eq!(report.warnings[0].path, root.join("pi-profile/missing"));
}

#[test]
fn discovers_cursor_copilot_and_opencode_global_roots() {
    let home = tempdir().unwrap();
    let root = home.path();
    let mut config = ScanConfig::new(root);
    config.copilot_home = root.join("copilot-profile");
    config.opencode_config_home = root.join("xdg");
    write(
        root,
        ".cursor/skills/group/cursor-only/SKILL.md",
        "# cursor",
    );
    write(root, ".codex/skills/codex-only/SKILL.md", "# codex");
    write(root, ".claude/skills/claude-only/SKILL.md", "# claude");
    write(
        root,
        "copilot-profile/skills/copilot-only/SKILL.md",
        "# copilot",
    );
    write(
        root,
        "xdg/opencode/skills/opencode-only/SKILL.md",
        "# opencode",
    );
    write(
        root,
        "xdg/opencode/skills/local/SKILL.md",
        "---\nname: shared\n---\n",
    );
    write(root, ".agents/skills/shared/SKILL.md", "# shared");

    let cursor = scan_agent(Agent::Cursor, &config);
    assert_eq!(
        names(&cursor),
        ["claude-only", "codex-only", "cursor-only", "shared"]
    );
    let copilot = scan_agent(Agent::Copilot, &config);
    assert_eq!(names(&copilot), ["copilot-only", "shared"]);
    let opencode = scan_agent(Agent::OpenCode, &config);
    assert_eq!(names(&opencode), ["claude-only", "opencode-only", "shared"]);
    assert_eq!(
        opencode.skills[2].path,
        root.join("xdg/opencode/skills/local/SKILL.md")
    );
    assert!(
        [cursor, copilot, opencode]
            .iter()
            .all(|report| report.warnings.is_empty())
    );
}

#[cfg(unix)]
#[test]
fn follows_linked_skills_without_looping() {
    use std::os::unix::fs::symlink;

    let home = tempdir().unwrap();
    let root = home.path();
    let shared = root.join(".agents/skills");
    fs::create_dir_all(&shared).unwrap();
    write(root, "installed/SKILL.md", "---\nname: linked\n---\n");
    symlink(root.join("installed"), shared.join("link")).unwrap();
    symlink(&shared, shared.join("loop")).unwrap();
    let report = scan_agent(Agent::Codex, &ScanConfig::new(root));
    assert_eq!(names(&report), ["linked"]);
    assert_eq!(report.skills[0].path, shared.join("link/SKILL.md"));
    assert_eq!(report.warnings.len(), 1);
    assert_eq!(report.warnings[0].path, shared.join("loop"));
}
