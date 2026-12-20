#[cfg(not(feature = "ct40-probe"))]
mod qualification;

#[cfg(not(feature = "ct40-probe"))]
fn main() -> Result<std::process::ExitCode, Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--leak-test")) {
        let count = match args.next() {
            Some(arg) => arg.to_str().ok_or("invalid iteration count")?.parse()?,
            None => 10_000,
        };
        let inputs = args
            .next()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "inputs".into());
        if args.next().is_some() {
            return Err("usage: gaseq-qual --leak-test [N [INPUT_DIRECTORY]]".into());
        }
        return qualification::leak::run(count, &inputs);
    }
    qualification::main()
}

#[cfg(feature = "ct40-probe")]
fn main() -> std::process::ExitCode {
    eprintln!("gaseq-qual requires the Cantera 3.2 qualification SDK");
    std::process::ExitCode::FAILURE
}
