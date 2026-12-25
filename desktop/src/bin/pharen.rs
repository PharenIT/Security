//! The console program: on Windows the app itself has no console to write to.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(pharen_security::cli::main(&args))
}
