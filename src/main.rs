use std::process::ExitCode;

fn main() -> ExitCode {
    ktdelta::cli::run(std::env::args_os().skip(1))
}
