//! Entry point: serves the Language Server Protocol over stdio.

use std::process::ExitCode;

use lsp_server::Connection;

fn main() -> ExitCode {
    if std::env::args()
        .skip(1)
        .any(|arg| arg == "--version" || arg == "-V")
    {
        println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let (connection, io_threads) = Connection::stdio();
    let served = header42_lsp::run(&connection);
    // The writer thread only exits once every sender is gone.
    drop(connection);
    let joined = io_threads.join();

    match served.and(joined.map_err(Into::into)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("[header42-lsp] fatal: {error:#}");
            ExitCode::FAILURE
        }
    }
}
