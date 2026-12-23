use nro_server::{
    AppConfig, GAME_AUTHOR, SoakReport,
    logging::{self, Level},
    run_check, run_compact, run_server, run_soak,
};
use std::{fmt, process::ExitCode, time::Duration};

const DEFAULT_SOAK_CLIENTS: usize = 128;
const DEFAULT_SOAK_OPERATIONS: usize = 1_000;

fn main() -> ExitCode {
    let log_path = match logging::init_from_env() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("nro-server: cannot initialize file logging: {error}");
            return ExitCode::FAILURE;
        }
    };
    logging::install_panic_hook();
    logging::event(
        Level::Info,
        "process",
        "logger_initialized",
        &[("path", log_path.display().to_string())],
    );

    let exit_code = match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("\n[X] LOI KHOI DONG SERVER: {error}\n");
            logging::event(
                Level::Error,
                "process",
                "fatal",
                &[("error", error.to_string())],
            );
            ExitCode::FAILURE
        }
    };
    if let Err(error) = logging::flush() {
        eprintln!("nro-server: cannot flush the log file: {error}");
    }
    exit_code
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let arguments = Arguments::parse(std::env::args().skip(1))?;
    let config = AppConfig::from_env()?;

    match arguments.command {
        Command::Help => print_help(&config),
        Command::Compact => {
            run_compact(&config)?;
        }
        Command::Check => {
            let report = run_check(&config)?;
            println!(
                "check ok: game={} author={} data_files={} data_bytes={} items={} item_options={}",
                config.server_name,
                GAME_AUTHOR,
                report.data.files,
                report.data.bytes,
                report.catalog.items,
                report.catalog.item_options
            );
        }
        Command::Soak {
            clients,
            operations,
        } => {
            let report = run_soak(&config, clients, operations)?;
            print_soak_report(&report);
            if !report.passed() {
                return Err(CliError::SoakFailed.into());
            }
        }
        Command::Serve { run_for } => {
            println!("=== {} (By {}) ===", config.server_name, GAME_AUTHOR);
            println!("  [+] Game Server Port: {}", config.bind_addr);
            println!("  [+] Web Admin Dashboard: http://localhost:8080");
            run_server(&config, run_for)?;
        }
    }
    Ok(())
}

fn print_help(config: &AppConfig) {
    println!(
        "{} - author {}\n\
         Usage:\n\
           nro-server [--run-for SECONDS]\n\
           nro-server --check\n\
           nro-server --soak [--clients COUNT] [--operations COUNT]\n\
         \n\
         Options:\n\
           --check              Validate data and world bootstrap, then exit\n\
           --soak               Run the bounded world performance gate, then exit\n\
           --clients COUNT      Synthetic clients for --soak (default: {DEFAULT_SOAK_CLIENTS})\n\
           --operations COUNT   Moves per synthetic client (default: {DEFAULT_SOAK_OPERATIONS})\n\
           --run-for SECONDS    Stop the live server after the requested duration\n\
           -h, --help           Show this help",
        config.server_name, GAME_AUTHOR
    );
}

fn print_soak_report(report: &SoakReport) {
    println!(
        "soak {}: clients={} operations={} errors={} elapsed_ms={} ops_per_second={} \
         latency_us[p50={},p95={},p99={},max={}] ticks={} overruns={} \
         dropped_update_batches={} max_queue={}",
        if report.passed() { "ok" } else { "failed" },
        report.clients,
        report.operations,
        report.errors,
        report.elapsed.as_millis(),
        report.operations_per_second,
        report.latency_p50.as_micros(),
        report.latency_p95.as_micros(),
        report.latency_p99.as_micros(),
        report.latency_max.as_micros(),
        report.tick_metrics.ticks,
        report.tick_metrics.overruns,
        report.tick_metrics.dropped_update_batches,
        report.tick_metrics.maximum_queue_depth,
    );
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Arguments {
    command: Command,
}

impl Arguments {
    fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Self, CliError> {
        let mut check = false;
        let mut soak = false;
        let mut compact = false;
        let mut help = false;
        let mut clients = None;
        let mut operations = None;
        let mut run_for = None;
        let mut arguments = arguments.into_iter();

        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "-h" | "--help" => help = true,
                "--check" if !check => check = true,
                "--check" => return Err(CliError::DuplicateOption("--check")),
                "--compact" if !compact => compact = true,
                "--compact" => return Err(CliError::DuplicateOption("--compact")),
                "--soak" if !soak => soak = true,
                "--soak" => return Err(CliError::DuplicateOption("--soak")),
                "--clients" => {
                    clients = Some(parse_value(
                        "--clients",
                        clients.as_ref(),
                        arguments.next(),
                    )?);
                }
                "--operations" => {
                    operations = Some(parse_value(
                        "--operations",
                        operations.as_ref(),
                        arguments.next(),
                    )?);
                }
                "--run-for" => {
                    let seconds = parse_value("--run-for", run_for.as_ref(), arguments.next())?;
                    run_for = Some(seconds);
                }
                _ if argument.starts_with('-') => return Err(CliError::UnknownOption(argument)),
                _ => return Err(CliError::UnexpectedArgument(argument)),
            }
        }

        if help {
            return Ok(Self {
                command: Command::Help,
            });
        }
        if check && (soak || clients.is_some() || operations.is_some() || run_for.is_some()) {
            return Err(CliError::ConflictingModes);
        }
        if soak && run_for.is_some() {
            return Err(CliError::ConflictingModes);
        }
        if !soak && (clients.is_some() || operations.is_some()) {
            return Err(CliError::SoakOptionWithoutSoak);
        }

        let command = if compact {
            Command::Compact
        } else if check {
            Command::Check
        } else if soak {
            Command::Soak {
                clients: clients.unwrap_or(DEFAULT_SOAK_CLIENTS),
                operations: operations.unwrap_or(DEFAULT_SOAK_OPERATIONS),
            }
        } else {
            Command::Serve {
                run_for: run_for.map(Duration::from_secs),
            }
        };
        Ok(Self { command })
    }
}

fn parse_value<T: std::str::FromStr>(
    option: &'static str,
    previous: Option<&T>,
    value: Option<String>,
) -> Result<T, CliError> {
    if previous.is_some() {
        return Err(CliError::DuplicateOption(option));
    }
    let value = value.ok_or(CliError::MissingValue(option))?;
    value
        .parse()
        .map_err(|_| CliError::InvalidValue { option, value })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Command {
    Help,
    Check,
    Compact,
    Soak { clients: usize, operations: usize },
    Serve { run_for: Option<Duration> },
}

#[derive(Debug, Eq, PartialEq)]
enum CliError {
    UnknownOption(String),
    UnexpectedArgument(String),
    MissingValue(&'static str),
    InvalidValue { option: &'static str, value: String },
    DuplicateOption(&'static str),
    ConflictingModes,
    SoakOptionWithoutSoak,
    SoakFailed,
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption(option) => write!(formatter, "unknown option `{option}`"),
            Self::UnexpectedArgument(argument) => {
                write!(formatter, "unexpected argument `{argument}`")
            }
            Self::MissingValue(option) => write!(formatter, "{option} requires a value"),
            Self::InvalidValue { option, value } => {
                write!(formatter, "invalid value `{value}` for {option}")
            }
            Self::DuplicateOption(option) => {
                write!(formatter, "{option} was provided more than once")
            }
            Self::ConflictingModes => {
                formatter.write_str("--check, --soak and --run-for cannot be combined")
            }
            Self::SoakOptionWithoutSoak => {
                formatter.write_str("--clients and --operations require --soak")
            }
            Self::SoakFailed => formatter.write_str("soak performance gate failed"),
        }
    }
}

impl std::error::Error for CliError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Arguments, CliError> {
        Arguments::parse(arguments.iter().map(ToString::to_string))
    }

    #[test]
    fn parses_soak_workload() {
        assert_eq!(
            parse(&["--soak", "--clients", "8", "--operations", "25"]).unwrap(),
            Arguments {
                command: Command::Soak {
                    clients: 8,
                    operations: 25,
                },
            }
        );
    }

    #[test]
    fn rejects_unknown_and_malformed_options() {
        assert!(matches!(
            parse(&["--unknown"]),
            Err(CliError::UnknownOption(_))
        ));
        assert!(matches!(
            parse(&["--run-for"]),
            Err(CliError::MissingValue("--run-for"))
        ));
        assert!(matches!(
            parse(&["--clients", "8"]),
            Err(CliError::SoakOptionWithoutSoak)
        ));
        assert!(matches!(
            parse(&["--check", "--soak"]),
            Err(CliError::ConflictingModes)
        ));
    }
}
