use std::{io, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let kept = Path::new("lights.json");
    match simulated_integration::run(io::stdin().lock(), io::stdout().lock(), kept) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("the simulated integration stopped: {error}");
            ExitCode::FAILURE
        }
    }
}
