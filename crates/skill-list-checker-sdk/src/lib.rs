//! Discover user-global agent skills without starting the agent or executing a skill.
//!
//! Results are typed Rust values. The SDK does not print anything or choose an
//! output format; callers can use the values directly or serialize them with Serde.
//!
//! ```no_run
//! use skill_list_checker_sdk::{Agent, ScanConfig, scan_agent};
//!
//! let config = ScanConfig::from_env()?;
//! let report = scan_agent(Agent::Codex, &config);
//! for skill in &report.skills {
//!     println!("{}: {}", skill.name, skill.path.display());
//! }
//! # Ok::<(), std::io::Error>(())
//! ```

use std::env;
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::{DirEntry, WalkDir};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Codex,
    Claude,
    Gemini,
    Pi,
    Cursor,
    Copilot,
    OpenCode,
}

impl Agent {
    pub const ALL: [Self; 7] = [
        Self::Codex,
        Self::Claude,
        Self::Gemini,
        Self::Pi,
        Self::Cursor,
        Self::Copilot,
        Self::OpenCode,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Gemini => "Gemini CLI",
            Self::Pi => "Pi",
            Self::Cursor => "Cursor",
            Self::Copilot => "GitHub Copilot CLI",
            Self::OpenCode => "OpenCode",
        }
    }
}

impl fmt::Display for Agent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Paths used to find user-level skills. `gemini_home` is the parent of `.gemini`.
#[derive(Debug, Clone)]
pub struct ScanConfig {
    pub home: PathBuf,
    pub codex_home: PathBuf,
    pub claude_config_dir: PathBuf,
    pub gemini_home: PathBuf,
    pub pi_agent_dir: PathBuf,
    pub copilot_home: PathBuf,
    /// The parent of the `opencode` configuration directory.
    pub opencode_config_home: PathBuf,
}

impl ScanConfig {
    /// Use default locations relative to an explicit home; ignores environment overrides.
    pub fn new(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Self {
            codex_home: home.join(".codex"),
            claude_config_dir: home.join(".claude"),
            gemini_home: home.clone(),
            pi_agent_dir: home.join(".pi/agent"),
            copilot_home: home.join(".copilot"),
            opencode_config_home: home.join(".config"),
            home,
        }
    }

    /// Resolve the current user's home and agent-specific environment overrides.
    pub fn from_env() -> io::Result<Self> {
        let home = dirs::home_dir().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "could not determine the user home directory",
            )
        })?;
        let mut config = Self::new(home);
        for (key, path) in [
            ("CODEX_HOME", &mut config.codex_home),
            ("CLAUDE_CONFIG_DIR", &mut config.claude_config_dir),
            ("GEMINI_CLI_HOME", &mut config.gemini_home),
            ("PI_CODING_AGENT_DIR", &mut config.pi_agent_dir),
            ("COPILOT_HOME", &mut config.copilot_home),
        ] {
            if let Some(value) = env::var_os(key).filter(|value| !value.is_empty()) {
                *path = value.into();
            }
        }
        if let Some(path) = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            config.opencode_config_home = path;
        }
        Ok(config)
    }

    /// Return the standard search roots, including roots that don't exist.
    /// For Pi, `scan_agent` can also report roots explicitly configured in settings.
    pub fn roots(&self, agent: Agent) -> Vec<PathBuf> {
        match agent {
            Agent::Codex => vec![
                self.home.join(".agents/skills"),
                self.codex_home.join("skills"),
            ],
            Agent::Claude => vec![
                self.claude_config_dir.join("skills"),
                self.claude_config_dir.join("skills/synced"),
            ],
            Agent::Gemini => vec![
                self.gemini_home.join(".agents/skills"),
                self.gemini_home.join(".gemini/skills"),
            ],
            Agent::Pi => vec![
                self.pi_agent_dir.join("skills"),
                self.home.join(".agents/skills"),
            ],
            Agent::Cursor => vec![
                self.home.join(".cursor/skills"),
                self.home.join(".agents/skills"),
                self.home.join(".claude/skills"),
                self.home.join(".codex/skills"),
            ],
            Agent::Copilot => vec![
                self.copilot_home.join("skills"),
                self.home.join(".agents/skills"),
            ],
            Agent::OpenCode => vec![
                self.opencode_config_home.join("opencode/skills"),
                self.home.join(".agents/skills"),
                self.home.join(".claude/skills"),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skill {
    pub name: String,
    pub description: Option<String>,
    /// The discovered skill file (`SKILL.md` or a standalone Pi Markdown file), preserving symlink spelling.
    pub path: PathBuf,
    pub root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScanWarning {
    pub path: PathBuf,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentSkills {
    pub agent: Agent,
    pub roots: Vec<PathBuf>,
    pub skills: Vec<Skill>,
    pub warnings: Vec<ScanWarning>,
}

/// Inventory a single agent's user-global skills. Missing roots are normal;
/// other scan errors are reported without discarding successful results.
/// Gemini, Pi, and OpenCode resolve name collisions in search-root order.
pub fn scan_agent(agent: Agent, config: &ScanConfig) -> AgentSkills {
    let mut report = AgentSkills {
        agent,
        roots: config.roots(agent),
        skills: Vec::new(),
        warnings: Vec::new(),
    };
    for (index, root) in report.roots.iter().enumerate() {
        scan_root(
            root,
            agent,
            index == 0,
            &mut report.skills,
            &mut report.warnings,
        );
    }
    if agent == Agent::Pi {
        scan_pi_configured(config, &mut report);
    }
    // Stable sort preserves root precedence for identical names.
    report.skills.sort_by(|a, b| a.name.cmp(&b.name));
    if matches!(agent, Agent::Gemini | Agent::Pi | Agent::OpenCode) {
        report
            .skills
            .dedup_by(|later, earlier| later.name == earlier.name);
    }
    report
}

/// Inventory all supported agents in CLI display order.
pub fn scan_all(config: &ScanConfig) -> Vec<AgentSkills> {
    Agent::ALL
        .into_iter()
        .map(|agent| scan_agent(agent, config))
        .collect()
}

fn scan_root(
    root: &Path,
    agent: Agent,
    primary_root: bool,
    skills: &mut Vec<Skill>,
    warnings: &mut Vec<ScanWarning>,
) {
    let mut warn = |path: &Path, message: &dyn fmt::Display| {
        warnings.push(ScanWarning {
            path: path.to_owned(),
            message: message.to_string(),
        });
    };
    match fs::metadata(root) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return warn(root, &"expected a directory"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => return warn(root, &error),
    }

    let walker = WalkDir::new(root).follow_links(true).sort_by_file_name();
    let walker = if matches!(agent, Agent::Claude | Agent::Gemini | Agent::Copilot) {
        walker.max_depth(2)
    } else {
        walker
    };
    let entries = walker.into_iter().filter_entry(|entry: &DirEntry| {
        if entry.depth() == 0 {
            return true;
        }
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.')
            || (matches!(
                agent,
                Agent::Gemini | Agent::Pi | Agent::Cursor | Agent::OpenCode
            ) && name == "node_modules")
            || (agent == Agent::Claude && primary_root && entry.depth() == 1 && name == "synced")
        {
            return false;
        }
        // Pi treats a directory with SKILL.md as one skill, not another search root.
        agent != Agent::Pi
            || name == "SKILL.md"
            || !entry
                .path()
                .parent()
                .is_some_and(|parent| parent.join("SKILL.md").is_file())
    });
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                warn(error.path().unwrap_or(root), &error);
                continue;
            }
        };
        let declared = entry.file_name() == "SKILL.md"
            && (!matches!(agent, Agent::Claude | Agent::Copilot) || entry.depth() == 2);
        let pi_markdown =
            agent == Agent::Pi && primary_root && entry.depth() == 1 && is_markdown(entry.path());
        if entry.file_type().is_file() && (declared || pi_markdown) {
            match read_skill(entry.path(), root) {
                Ok(skill) if declared || skill.description.is_some() => skills.push(skill),
                Ok(_) => {}
                Err(error) => warn(entry.path(), &error),
            }
        }
    }
}

fn is_markdown(path: &Path) -> bool {
    path.extension() == Some(OsStr::new("md"))
}

#[derive(Deserialize)]
struct PiSettings {
    #[serde(default)]
    skills: Vec<String>,
}

fn scan_pi_configured(config: &ScanConfig, report: &mut AgentSkills) {
    let settings_path = config.pi_agent_dir.join("settings.json");
    let read_settings = || -> io::Result<PiSettings> {
        let bytes = fs::read(&settings_path)?;
        serde_json::from_slice(&bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    };
    let settings = match read_settings() {
        Ok(settings) => settings,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => {
            report.warnings.push(ScanWarning {
                path: settings_path,
                message: error.to_string(),
            });
            return;
        }
    };
    for configured in settings.skills {
        let path = configured.trim();
        // These are selectors for already discovered resources, not paths to scan.
        if path.is_empty() || path.starts_with(['!', '-', '+']) {
            continue;
        }
        let path = if path == "~" {
            config.home.clone()
        } else if let Some(relative) = path.strip_prefix("~/") {
            config.home.join(relative)
        } else {
            config.pi_agent_dir.join(path)
        };
        match fs::metadata(&path) {
            Ok(metadata) if metadata.is_dir() => {
                if !report.roots.contains(&path) {
                    scan_root(
                        &path,
                        Agent::Pi,
                        true,
                        &mut report.skills,
                        &mut report.warnings,
                    );
                    report.roots.push(path);
                }
            }
            Ok(metadata) if metadata.is_file() && is_markdown(&path) => {
                let root = path.parent().unwrap_or(Path::new("."));
                if !report.roots.iter().any(|existing| existing == root) {
                    report.roots.push(root.to_owned());
                }
                match read_skill(&path, root) {
                    Ok(skill)
                        if path.file_name() == Some(OsStr::new("SKILL.md"))
                            || skill.description.is_some() =>
                    {
                        report.skills.push(skill)
                    }
                    Ok(_) => {}
                    Err(error) => report.warnings.push(ScanWarning {
                        path,
                        message: error.to_string(),
                    }),
                }
            }
            Ok(_) => report.warnings.push(ScanWarning {
                path,
                message: "expected a skill directory or Markdown file".into(),
            }),
            Err(error) => report.warnings.push(ScanWarning {
                path,
                message: error.to_string(),
            }),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct Frontmatter {
    name: Option<String>,
    description: Option<String>,
}

fn read_skill(path: &Path, root: &Path) -> io::Result<Skill> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut metadata = Frontmatter::default();
    if line.trim_start_matches('\u{feff}').trim_end() == "---" {
        let mut yaml = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "unclosed YAML frontmatter",
                ));
            }
            if matches!(line.trim_end(), "---" | "...") {
                break;
            }
            yaml.push_str(&line);
        }
        metadata = serde_yaml_ng::from_str::<Option<Frontmatter>>(&yaml)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?
            .unwrap_or_default();
    }
    let fallback = || {
        path.parent()
            .and_then(Path::file_name)
            .unwrap_or_else(|| OsStr::new("SKILL"))
            .to_string_lossy()
            .into_owned()
    };
    Ok(Skill {
        name: tidy(metadata.name).unwrap_or_else(fallback),
        description: tidy(metadata.description),
        path: path.to_owned(),
        root: root.to_owned(),
    })
}

fn tidy(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}
