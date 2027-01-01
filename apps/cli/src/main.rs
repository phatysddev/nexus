mod cli;
mod commands;
mod output;

use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use nexus_core::NexusRuntime;
use nexus_core::scheduler::{EventEmitter, RuntimeEvent};

use crate::cli::Cli;
use crate::output::eprint_redacted;

#[derive(Default)]
struct CliEventEmitter;

impl EventEmitter for CliEventEmitter {
    fn emit(&self, _event: RuntimeEvent<'_>) {}

    fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
        Ok(())
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let parsed = Cli::parse();
    if matches!(parsed.command, crate::cli::Command::Doctor) {
        return match commands::run_doctor(parsed.json).await {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(err) => {
                eprint_redacted(&err);
                ExitCode::FAILURE
            }
        };
    }

    let runtime = match NexusRuntime::initialize(Arc::new(CliEventEmitter)) {
        Ok(rt) => Arc::new(rt),
        Err(err) => {
            eprint_redacted(&err.to_string());
            return ExitCode::FAILURE;
        }
    };

    match Box::pin(commands::dispatch(&runtime, parsed.command, parsed.json)).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprint_redacted(&err);
            ExitCode::FAILURE
        }
    }
}
