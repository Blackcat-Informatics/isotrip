// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Turn an interrupt of the process into a request for cancellation.
//!
//! Unix handles `SIGINT`. Windows handles every console control event. WASI
//! delivers no interrupt, so its program installs nothing and calls no
//! platform function. This module holds all the `unsafe` code of the command.
//!
//! A handler runs at any point of the program, on Unix inside the interrupted
//! thread. It therefore does one thing: it reads a `OnceLock`, which is one
//! atomic load once the value is set and is set before the handler exists, and
//! it calls [`Cancellation::cancel`], which is one atomic store. It takes no
//! lock, allocates nothing, formats nothing, cannot panic and leaves `errno`
//! as it is.

use isotrip::Cancellation;
use std::{io, sync::Arc};

/// Cancel `stop` when the process is interrupted.
///
/// # Errors
/// Fails when a handler is already installed in this process, or when the
/// platform refuses the handler. On WASI, which delivers no interrupt, it
/// installs nothing and succeeds.
#[cfg_attr(
    target_os = "wasi",
    expect(
        clippy::unnecessary_wraps,
        reason = "every target has the same signature"
    )
)]
pub(crate) fn install(stop: &Arc<Cancellation>) -> io::Result<()> {
    #[cfg(any(unix, windows))]
    {
        TOKEN.set(Arc::clone(stop)).map_err(|_| {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "an interrupt handler is already installed",
            )
        })?;
        register()
    }
    #[cfg(target_os = "wasi")]
    {
        let _ = stop;
        Ok(())
    }
}

/// The token that the handler cancels.
#[cfg(any(unix, windows))]
static TOKEN: std::sync::OnceLock<Arc<Cancellation>> = std::sync::OnceLock::new();

/// The whole work of a handler.
#[cfg(any(unix, windows))]
fn request() {
    if let Some(stop) = TOKEN.get() {
        stop.cancel();
    }
}

/// `SIGINT` has this number on every Unix.
#[cfg(unix)]
const SIGINT: std::ffi::c_int = 2;

/// Send `SIGINT` to `child`, which has not been waited for, so that a test can
/// interrupt the command.
///
/// # Errors
/// Fails when the platform refuses the signal.
#[cfg(all(test, unix))]
pub(crate) fn send_interrupt(child: &std::process::Child) -> io::Result<()> {
    use std::ffi::c_int;

    // SAFETY: the declaration matches the C `kill`, whose `pid_t` is an `int`.
    unsafe extern "C" {
        fn kill(process: c_int, signal: c_int) -> c_int;
    }

    let process = c_int::try_from(child.id()).map_err(io::Error::other)?;
    // SAFETY: `kill` takes two integers and touches no memory of this program.
    // The identifier of a child that has not been waited for names no other
    // process.
    if unsafe { kill(process, SIGINT) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
fn register() -> io::Result<()> {
    use std::ffi::c_int;

    /// `SIG_ERR` is the handler address with every bit set.
    const SIG_ERR: usize = usize::MAX;

    extern "C" fn handle(_signal: c_int) {
        request();
    }

    // SAFETY: the declaration matches the C `signal` of the Unix C libraries
    // that std links. The handler argument is a `void (*)(int)`, and the
    // returned previous handler is pointer-sized, so `usize` receives it.
    unsafe extern "C" {
        fn signal(signum: c_int, handler: extern "C" fn(c_int)) -> usize;
    }

    // `signal` of glibc, musl and macOS keeps the handler installed and
    // restarts an interrupted read or write, so the running operation goes on
    // until it next checks its token.
    //
    // SAFETY: `SIGINT` is a valid signal that may be caught, and `handle` is a
    // function of the required type that lives as long as the process. It does
    // only async-signal-safe work: see the module documentation.
    if unsafe { signal(SIGINT, handle) } == SIG_ERR {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
fn register() -> io::Result<()> {
    /// `TRUE` marks the event as handled, so the default handler, which ends
    /// the process, does not run.
    extern "system" fn handle(_event: u32) -> i32 {
        request();
        1
    }

    // SAFETY: the declaration matches `SetConsoleCtrlHandler` of `kernel32`:
    // a `PHANDLER_ROUTINE`, which is `BOOL WINAPI (DWORD)`, and a `BOOL`,
    // returning a `BOOL`.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
    }

    // SAFETY: `handle` has the type of a handler routine and lives as long as
    // the process. Windows runs it on a thread of its own, and all it touches
    // is a `OnceLock` and an atomic, which threads may share.
    if unsafe { SetConsoleCtrlHandler(handle, 1) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
