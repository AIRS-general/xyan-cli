//! CLI entrypoint for the `xyan` binary, including argument parsing,
//! startup dispatch, and logging initialization.

use std::fs::{self, OpenOptions};
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;
use xyan_config::{Config, ConfigOverrides, global_config_path, log_file_path};
use xyan_core::Agent;
use xyan_llm::LlamaCppProvider;

/// Defines the top-level CLI surface for the `xyan` binary.
///
/// Global flags declared here are available to every subcommand.
#[derive(Debug, Parser)]
#[command(name = "xyan", version, about = "Local AI agent")]  // command from clap
struct Cli {
    /// Overrides the configured model for this invocation only.
    #[arg(long, global = true)]
    model: Option<String>,

    /// Overrides the workspace root used by the agent and tools.
    #[arg(long, global = true)]
    workspace_root: Option<PathBuf>,

    /// Selects a non-default execution mode.
    ///
    /// If omitted, the program starts the interactive TUI.
    #[command(subcommand)]
    command: Option<Command>,
}

/// Enumerates the supported top-level CLI subcommands.
#[derive(Debug, Subcommand)]
enum Command {
    /// Runs a single non-interactive prompt and prints the model output.
    Exec {
        /// Contains the user prompt sent to the model.
        prompt: String,
    },
    /// Intended to restore a previous session by ID.
    Resume {
        /// Identifies the session to restore.
        session_id: String,
    },
    /// Intended to list saved sessions.
    Sessions,
    /// Namespaces configuration-related utility commands.
    Config {
        /// Selects the specific configuration utility to run.
        #[command(subcommand)]
        command: ConfigCommand,
    },
}

/// Enumerates utility commands under `xyan config`.
#[derive(Debug, Subcommand)]
enum ConfigCommand {
    /// Prints the location of the global config file.
    Path,
}

/// Parses CLI input, loads configuration, initializes logging, and dispatches
/// into the selected execution mode.
///
/// If the user supplies a subcommand, this entrypoint runs the corresponding
/// non-interactive flow. Without a subcommand, it launches the interactive TUI.
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Parse CLI flags and subcommands from the current process arguments.
    let cli = Cli::parse();

    // Initialize tracing before any substantial work so startup and runtime
    // events are captured as early as possible.
    init_logging()?;

    // Resolve the effective configuration by combining CLI overrides with the
    // project's normal config lookup rules.
    let config = Config::load(ConfigOverrides {
        model: cli.model,
        workspace_root: cli.workspace_root,
    })?;

    // Dispatch into the requested execution mode.
    match cli.command {
        Some(Command::Exec { prompt }) => exec(config, prompt).await,
        Some(Command::Resume { session_id }) => {
            // This subcommand exists in the CLI surface already, but the
            // actual session restore flow has not been implemented yet.
            println!("session resume is scaffolded but not implemented yet: {session_id}");
            Ok(())
        }
        Some(Command::Sessions) => {
            // Same idea here: expose the future command shape now, while
            // making the current unimplemented state explicit to the user.
            println!("session listing is scaffolded but not implemented yet");
            Ok(())
        }
        Some(Command::Config {
            // xyan config path
            command: ConfigCommand::Path,
        }) => {
            // Print the resolved global config path for discovery/debugging.
            println!("{}", global_config_path().display());
            Ok(())
        }
        None => {
            // No subcommand means the user wants the interactive terminal UI.
            let mut app = xyan_tui::TuiApp::default();
            app.run()
        }
    }
}

/// Runs a single prompt through the agent without starting the TUI.
///
/// This is the implementation behind `xyan exec`. It constructs the concrete
/// model provider from the resolved configuration, executes one prompt/response
/// cycle, and writes the final model output to stdout.
async fn exec(config: Config, prompt: String) -> anyhow::Result<()> {
    // Build the concrete model provider using the configured llama.cpp base URL.
    let provider = LlamaCppProvider::new(config.llama_base_url);

    // Construct the core agent with the selected model name.
    let mut agent = Agent::new(provider, config.model);

    // Execute one prompt/response cycle and wait for the final output.
    let output = agent.exec(prompt).await?;

    // In non-interactive mode, write the model response directly to stdout.
    print!("{output}");
    Ok(())
}

/// Initializes tracing with a best-effort file sink and stderr fallback.
///
/// The logger first tries to create and open the configured log file. If that
/// succeeds, tracing writes structured logs there without ANSI color codes. If
/// file setup fails, tracing still starts and falls back to the default stderr
/// writer so logging remains available.
fn init_logging() -> anyhow::Result<()> {
    // Determine the log file path managed by the config crate.
    let path = log_file_path();

    // Best-effort file logger setup:
    // - create the parent directory if needed
    // - open the log file in append mode
    // If any of those steps fail, logging falls back to the default stderr sink.
    let file = path.parent().and_then(|parent| {
        fs::create_dir_all(parent).ok()?;
        OpenOptions::new()
            .create(true)  // Create the file if it doesn't exist
            .append(true)  // Open in append mode to preserve existing content
            .open(&path)  // Attempt to open the file
            .ok()  // If the open operation fails, return None
    });

    if let Some(file) = file {
        // When the file is available, configure tracing to write there. The
        // writer closure clones the handle because tracing may request a fresh
        // writer instance for individual log events.
        tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::from_default_env())
            .with_writer(move || file.try_clone().expect("clone log file"))
            .with_ansi(false)
            .init();
    } else {
        // Fallback path: still enable tracing, but use the subscriber's
        // default writer (to stderr) so logging continues even if file setup fails.
        tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::from_default_env())
            .with_ansi(false)
            .init();
    }

    Ok(())
}
