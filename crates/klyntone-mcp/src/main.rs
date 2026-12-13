use std::process::ExitCode;

use klyntone_mcp::{
    CliAction, HeadlessExecutor, LiveIpcExecutor, McpServer, help_text, parse_cli_args,
};
use tracing_subscriber::EnvFilter;

fn init_stderr_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();
}

fn main() -> ExitCode {
    init_stderr_logging();

    let action = match parse_cli_args(std::env::args().skip(1)) {
        Ok(action) => action,
        Err(err) => {
            eprintln!("klyntone-mcp: {err}");
            return ExitCode::from(2);
        }
    };

    let opts = match action {
        CliAction::Help => {
            println!("{}", help_text());
            return ExitCode::SUCCESS;
        }
        CliAction::Version => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        CliAction::Run(opts) => opts,
    };

    if opts.live {
        let executor = match LiveIpcExecutor::connect(opts.socket.clone()) {
            Ok(exec) => exec,
            Err(err) => {
                eprintln!("klyntone-mcp: failed to connect to live klyntone-app IPC: {err}");
                return ExitCode::from(2);
            }
        };

        tracing::info!(
            endpoint = %executor.session_info().endpoint,
            pid = executor.session_info().pid,
            "starting klyntone-mcp live IPC stdio server"
        );

        let mut server = McpServer::new(executor);
        if let Err(err) = server.run_stdio() {
            eprintln!("klyntone-mcp: live stdio server error: {err}");
            return ExitCode::FAILURE;
        }

        return ExitCode::SUCCESS;
    }

    let executor =
        match HeadlessExecutor::from_options(opts.project.as_deref(), opts.render_dir.as_deref()) {
            Ok(exec) => exec,
            Err(err) => {
                eprintln!("klyntone-mcp: failed to initialize headless executor: {err}");
                return ExitCode::FAILURE;
            }
        };

    tracing::info!(
        project = ?opts.project,
        render_dir = ?opts.render_dir,
        "starting klyntone-mcp headless stdio server"
    );

    let mut server = McpServer::new(executor);
    if let Err(err) = server.run_stdio() {
        eprintln!("klyntone-mcp: stdio server error: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}
