use std::collections::BTreeMap;
use std::env;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use skill_list_checker_sdk::{Agent, AgentSkills, ScanConfig, scan_agent, scan_all};
use unicode_width::UnicodeWidthStr;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List skills installed in user-global directories.
    List {
        /// Only list skills for this agent (default: all agents).
        #[arg(short, long, value_enum)]
        agent: Option<AgentArg>,
        /// Emit a JSON array of agent reports.
        #[arg(long)]
        json: bool,
        /// When to use color in text output.
        #[arg(long, value_enum, default_value = "auto")]
        color: ColorChoice,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ColorChoice {
    Auto,
    Always,
    Never,
}

impl ColorChoice {
    fn enabled(self) -> bool {
        match self {
            Self::Auto => {
                io::stdout().is_terminal()
                    && !env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
                    && !env::var_os("TERM").is_some_and(|value| value == "dumb")
            }
            Self::Always => true,
            Self::Never => false,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum AgentArg {
    Codex,
    Claude,
    Gemini,
    Pi,
    Cursor,
    Copilot,
    #[value(name = "opencode")]
    OpenCode,
}

impl From<AgentArg> for Agent {
    fn from(value: AgentArg) -> Self {
        match value {
            AgentArg::Codex => Self::Codex,
            AgentArg::Claude => Self::Claude,
            AgentArg::Gemini => Self::Gemini,
            AgentArg::Pi => Self::Pi,
            AgentArg::Cursor => Self::Cursor,
            AgentArg::Copilot => Self::Copilot,
            AgentArg::OpenCode => Self::OpenCode,
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> io::Result<()> {
    let Command::List { agent, json, color } = cli.command;
    let config = ScanConfig::from_env()?;
    let reports = match agent {
        Some(agent) => vec![scan_agent(agent.into(), &config)],
        None => scan_all(&config),
    };
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    if json {
        serde_json::to_writer_pretty(&mut stdout, &reports)?;
        writeln!(stdout)?;
    } else {
        write_listing(&mut stdout, &reports, color.enabled())?;
        for report in &reports {
            for warning in &report.warnings {
                eprintln!(
                    "warning: {}: {}: {}",
                    report.agent,
                    warning.path.display(),
                    warning.message
                );
            }
        }
    }
    stdout.flush()
}

#[derive(Default)]
struct RootGroup<'a> {
    agents: Vec<Agent>,
    skills: BTreeMap<(&'a str, &'a Path), Vec<Agent>>,
}

fn write_listing(out: &mut impl Write, reports: &[AgentSkills], color: bool) -> io::Result<()> {
    let mut groups = BTreeMap::<&Path, RootGroup<'_>>::new();
    let mut name_column_width = 0;
    for report in reports {
        for skill in &report.skills {
            let group = groups.entry(&skill.root).or_default();
            if !group.agents.contains(&report.agent) {
                group.agents.push(report.agent);
            }
            let relative = skill.path.strip_prefix(&skill.root).unwrap_or(&skill.path);
            group
                .skills
                .entry((&skill.name, relative))
                .or_default()
                .push(report.agent);
            name_column_width = name_column_width.max(skill.name.width());
        }
    }

    for (index, (root, group)) in groups.iter().enumerate() {
        if index > 0 {
            writeln!(out)?;
        }
        write_agents(out, &group.agents, color)?;
        writeln!(out, " ({} skills)  {}", group.skills.len(), root.display())?;
        for (&(name, relative), agents) in &group.skills {
            let (tint, reset) = match agents.as_slice() {
                [agent] => agent_tint(*agent, color),
                _ => ("", ""),
            };
            let gap = name_column_width - name.width() + 2;
            write!(
                out,
                "  {tint}{name}{reset}{:gap$}{}",
                "",
                relative.display()
            )?;
            if agents.len() != group.agents.len() {
                write!(out, "  [")?;
                write_agents(out, agents, color)?;
                write!(out, "]")?;
            }
            writeln!(out)?;
        }
    }
    for (index, report) in reports
        .iter()
        .filter(|report| report.skills.is_empty())
        .enumerate()
    {
        if index > 0 || !groups.is_empty() {
            writeln!(out)?;
        }
        write_agents(out, &[report.agent], color)?;
        writeln!(out, " (0 skills)\n  No skills found.")?;
    }
    Ok(())
}

fn write_agents(out: &mut impl Write, agents: &[Agent], color: bool) -> io::Result<()> {
    for (index, &agent) in agents.iter().enumerate() {
        if index > 0 {
            write!(out, " / ")?;
        }
        let (tint, reset) = agent_tint(agent, color);
        write!(out, "{tint}{agent}{reset}")?;
    }
    Ok(())
}

fn agent_tint(agent: Agent, enabled: bool) -> (&'static str, &'static str) {
    if !enabled {
        return ("", "");
    }
    let tint = match agent {
        Agent::Codex => "\x1b[36m",    // cyan
        Agent::Claude => "\x1b[33m",   // yellow
        Agent::Gemini => "\x1b[35m",   // magenta
        Agent::Pi => "\x1b[32m",       // green
        Agent::Cursor => "\x1b[34m",   // blue
        Agent::Copilot => "\x1b[31m",  // red
        Agent::OpenCode => "\x1b[96m", // bright cyan
    };
    (tint, "\x1b[0m")
}
