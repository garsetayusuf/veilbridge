//! The `veilbridge` program. Everything it does lives in the library, so that it can be tested
//! and reused; see `veilbridge::run_cli`.

fn main() -> std::process::ExitCode {
    veilbridge::run_cli()
}
