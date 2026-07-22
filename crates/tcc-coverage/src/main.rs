use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os();
    let program = args.next().unwrap_or_default();
    let Some(input) = args.next() else {
        eprintln!("usage: {} COVERAGE-SECTION", program.to_string_lossy());
        return ExitCode::from(2);
    };
    if args.next().is_some() {
        eprintln!("usage: {} COVERAGE-SECTION", program.to_string_lossy());
        return ExitCode::from(2);
    }

    let result = fs::read(&input)
        .map_err(tcc_coverage::Error::Io)
        .and_then(|bytes| tcc_coverage::update_report(&bytes));
    match result {
        Ok(path) => {
            println!("{}", path.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("tcc-coverage: {error}");
            ExitCode::FAILURE
        }
    }
}
