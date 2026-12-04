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
}

impl Agent {
    pub const ALL: [Self; 3] = [Self::Codex, Self::Claude, Self::Gemini];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Gemini => "Gemini CLI",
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
}

impl ScanConfig {
    /// Use default locations relative to an explicit home; ignores environment overrides.
    pub fn new(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Self {
            codex_home: home.join(".codex"),
            claude_config_dir: home.join(".claude"),
            gemini_home: home.clone(),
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
        ] {
            if let Some(value) = env::var_os(key).filter(|value| !value.is_empty()) {
                *path = value.into();
            }
        }
        Ok(config)
    }

    /// Return the roots searched for this agent, including roots that don't exist.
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
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skill {
    pub name: String,
    pub description: Option<String>,
    /// The discovered path to `SKILL.md`, preserving any symlink spelling.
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
/// For Gemini, the shared `.agents/skills` root wins name collisions.
pub fn scan_agent(agent: Agent, config: &ScanConfig) -> AgentSkills {
    let mut report = AgentSkills {
        agent,
        roots: config.roots(agent),
        skills: Vec::new(),
        warnings: Vec::new(),
    };
    for (index, root) in report.roots.iter().enumerate() {
        let skip_synced = agent == Agent::Claude && index == 0;
        scan_root(
            root,
            agent,
            skip_synced,
            &mut report.skills,
            &mut report.warnings,
        );
    }
    // Stable sort preserves root precedence for identical names.
    report.skills.sort_by(|a, b| a.name.cmp(&b.name));
    if agent == Agent::Gemini {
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
    skip_synced: bool,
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
    let walker = if agent == Agent::Codex {
        walker
    } else {
        walker.max_depth(2)
    };
    let entries = walker.into_iter().filter_entry(|entry: &DirEntry| {
        entry.depth() == 0
            || (!entry.file_name().to_string_lossy().starts_with('.')
                && !(skip_synced && entry.depth() == 1 && entry.file_name() == "synced")
                && !(agent == Agent::Gemini && entry.file_name() == "node_modules"))
    });
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                warn(error.path().unwrap_or(root), &error);
                continue;
            }
        };
        if entry.file_type().is_file()
            && entry.file_name() == "SKILL.md"
            && (agent != Agent::Claude || entry.depth() == 2)
        {
            match read_skill(entry.path(), root) {
                Ok(skill) => skills.push(skill),
                Err(error) => warn(entry.path(), &error),
            }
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
