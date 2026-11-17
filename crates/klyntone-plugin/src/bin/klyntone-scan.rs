use std::env;
use std::process::ExitCode;

use klyntone_plugin::{PluginInfo, PluginScanner};

fn main() -> ExitCode {
    let mut json = false;

    for argument in env::args().skip(1) {
        match argument.as_str() {
            "--json" => json = true,
            "-h" | "--help" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("klyntone-scan: unknown argument `{other}`\n");
                print_help();
                return ExitCode::from(2);
            }
        }
    }

    let plugins = PluginScanner::new().scan();

    if json {
        match serde_json::to_string_pretty(&plugins) {
            Ok(output) => println!("{output}"),
            Err(error) => {
                eprintln!("klyntone-scan: failed to serialize plugins: {error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        print_table(&plugins);
    }

    ExitCode::SUCCESS
}

fn print_table(plugins: &[PluginInfo]) {
    if plugins.is_empty() {
        println!("No plugins found.");
        return;
    }

    let name_width = plugins
        .iter()
        .map(|plugin| plugin.name.chars().count())
        .chain(std::iter::once("NAME".len()))
        .max()
        .unwrap_or(4);

    println!("{:<7}  {:<name_width$}  PATH", "FORMAT", "NAME");
    for plugin in plugins {
        println!(
            "{:<7}  {:<name_width$}  {}",
            plugin.format_label(),
            plugin.name,
            plugin.path.display()
        );
    }
}

fn print_help() {
    println!(
        "Usage: klyntone-scan [OPTIONS]\n\n\
         Scan standard Linux plugin directories and print the results.\n\n\
         Options:\n\
           --json    Print JSON instead of a table\n\
           -h, --help\n"
    );
}
