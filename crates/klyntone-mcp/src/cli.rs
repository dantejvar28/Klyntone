//! CLI argument parsing for `klyntone-mcp`.

use std::path::PathBuf;

/// Parsed CLI configuration for `klyntone-mcp`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliOptions {
    pub project: Option<PathBuf>,
    pub render_dir: Option<PathBuf>,
    pub live: bool,
    pub socket: Option<PathBuf>,
}

/// Top-level CLI action resolved from command-line arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Run(CliOptions),
    Help,
    Version,
}

/// Human-readable CLI usage string.
pub fn help_text() -> &'static str {
    "klyntone-mcp — Model Context Protocol server for Klyntone\n\
\n\
USAGE:\n\
    klyntone-mcp [OPTIONS]\n\
\n\
OPTIONS:\n\
    --project <PATH>       Load an existing .klyntone project file at startup\n\
    --render-dir <DIR>     Directory used for render_range / render_stems WAV outputs\n\
    --live                 Connect to a running klyntone-app IPC session (Phase 4)\n\
    --socket <PATH>        Override IPC socket/pipe path for --live mode (Phase 4)\n\
    -h, --help             Print this help message\n\
    -V, --version          Print version information"
}

fn next_value<I>(iter: &mut I, flag: &str) -> Result<PathBuf, String>
where
    I: Iterator<Item = String>,
{
    let val = iter
        .next()
        .ok_or_else(|| format!("missing value for {flag}"))?;
    if val.trim().is_empty() {
        return Err(format!("value for {flag} must not be empty"));
    }
    Ok(PathBuf::from(val))
}

/// Parses CLI arguments (excluding argv[0]).
pub fn parse_cli_args<I>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let mut opts = CliOptions::default();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "-V" | "--version" => return Ok(CliAction::Version),
            "--live" => opts.live = true,
            "--project" => opts.project = Some(next_value(&mut iter, "--project")?),
            "--render-dir" => opts.render_dir = Some(next_value(&mut iter, "--render-dir")?),
            "--socket" => opts.socket = Some(next_value(&mut iter, "--socket")?),
            other => {
                if let Some(val) = other.strip_prefix("--project=") {
                    if val.trim().is_empty() {
                        return Err("value for --project must not be empty".to_string());
                    }
                    opts.project = Some(PathBuf::from(val));
                } else if let Some(val) = other.strip_prefix("--render-dir=") {
                    if val.trim().is_empty() {
                        return Err("value for --render-dir must not be empty".to_string());
                    }
                    opts.render_dir = Some(PathBuf::from(val));
                } else if let Some(val) = other.strip_prefix("--socket=") {
                    if val.trim().is_empty() {
                        return Err("value for --socket must not be empty".to_string());
                    }
                    opts.socket = Some(PathBuf::from(val));
                } else {
                    return Err(format!(
                        "unknown argument '{other}' (pass --help for usage)"
                    ));
                }
            }
        }
    }

    if opts.live && opts.project.is_some() {
        return Err("--project cannot be combined with --live".to_string());
    }

    Ok(CliAction::Run(opts))
}
