use rl_compiler::Program;
use std::{env, fs, path::Path, process::ExitCode};

const HELP: &str = "rlc check <file.rl|directory>
rlc ids <file.rl|directory>
rlc compile <file.rl|directory> [--target rust|json] [-o output]
rlc --version";

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_default();
    match command.as_str() {
        "--version" | "-V" => {
            println!("Ripple Language Compiler {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        "--help" | "-h" => {
            println!("{HELP}");
            return Ok(());
        }
        "check" | "compile" | "ids" => {}
        _ => return Err(HELP.into()),
    }
    let source = args.next().ok_or(HELP)?;
    let mut target = String::from("rust");
    let mut output = None;
    while let Some(key) = args.next() {
        match key.as_str() {
            "--target" if command == "compile" => target = args.next().ok_or(HELP)?,
            "-o" if command == "compile" => output = Some(args.next().ok_or(HELP)?),
            _ => return Err(HELP.into()),
        }
    }
    let program = Program::load(Path::new(&source))?;
    if command == "ids" {
        print!("{}", program.ids());
        return Ok(());
    }
    if command == "check" {
        println!("RL schema checked: {source}");
        return Ok(());
    }
    let result = match target.as_str() {
        "rust" => program.rust(),
        "json" => program.schema(),
        _ => return Err(HELP.into()),
    };
    if let Some(path) = output {
        if Path::new(&path)
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("rl"))
            || path == source
        {
            return Err("refusing to overwrite RL source".into());
        }
        fs::write(path, result).map_err(|e| e.to_string())?;
    } else {
        print!("{result}");
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
