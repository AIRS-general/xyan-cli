use std::fs::{self, OpenOptions};
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;
use xyan_config::{Config, ConfigOverrides, global_config_path, log_file_path};
use xyan_core::Agent;
use xyan_llm::OllamaProvider;

#[derive(Debug, Parser)]
#[command(name = "xyan", version, about = "Local AI coding agent")]
struct Cli {
    #[arg(long, global = true)]
    model: Option<String>,

    #[arg(long, global = true)]
    workspace_root: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    Exec {
        prompt: String,
    },
    Resume {
        session_id: String,
    },
    Sessions,
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
}

#[derive(Debug, Subcommand)]
enum ConfigCommand {
    Path,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    init_logging()?;

    let config = Config::load(ConfigOverrides {
        model: cli.model,
        workspace_root: cli.workspace_root,
    })?;

    match cli.command {
        Some(Command::Exec { prompt }) => exec(config, prompt).await,
        Some(Command::Resume { session_id }) => {
            println!("session resume is scaffolded but not implemented yet: {session_id}");
            Ok(())
        }
        Some(Command::Sessions) => {
            println!("session listing is scaffolded but not implemented yet");
            Ok(())
        }
        Some(Command::Config {
            command: ConfigCommand::Path,
        }) => {
            println!("{}", global_config_path().display());
            Ok(())
        }
        None => {
            let mut app = xyan_tui::TuiApp::default();
            app.run()
        }
    }
}

async fn exec(config: Config, prompt: String) -> anyhow::Result<()> {
    let provider = OllamaProvider::new(config.ollama_base_url);
    let mut agent = Agent::new(provider, config.model);
    let output = agent.exec(prompt).await?;
    print!("{output}");
    Ok(())
}

fn init_logging() -> anyhow::Result<()> {
    let path = log_file_path();
    let file = path.parent().and_then(|parent| {
        fs::create_dir_all(parent).ok()?;
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()
    });

    if let Some(file) = file {
        tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::from_default_env())
            .with_writer(move || file.try_clone().expect("clone log file"))
            .with_ansi(false)
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::from_default_env())
            .with_ansi(false)
            .init();
    }

    Ok(())
}
