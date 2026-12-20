#[cfg(not(feature = "ct40-probe"))]
mod qualification;

#[cfg(not(feature = "ct40-probe"))]
fn main() -> Result<std::process::ExitCode, Box<dyn std::error::Error>> {
    qualification::main()
}

#[cfg(feature = "ct40-probe")]
fn main() -> std::process::ExitCode {
    eprintln!("gaseq-qual requires the Cantera 3.2 qualification SDK");
    std::process::ExitCode::FAILURE
}
