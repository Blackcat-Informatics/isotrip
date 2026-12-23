// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Versioned C transport for the isotrip command protocol.
//! The engine reply describes the semantic outcome. Transport failure
//! invalidates every provisional byte, including a success report.

use std::{
    alloc::{Layout, alloc},
    ffi::c_void,
    panic::{UnwindSafe, catch_unwind},
    ptr, slice,
};

/// Major ABI generation of the exported symbols.
pub const ISOTRIP_ABI: u32 = 1;
/// The receiver accepted one full reply. Inspect its operation status.
pub const ISOTRIP_OK: u32 = 0;
/// Invalid handle, input span or receiver.
pub const ISOTRIP_INVALID: u32 = 1;
/// The receiver could not allocate space. Discard any provisional output.
pub const ISOTRIP_ALLOC: u32 = 2;
/// The receiver failed. Discard any provisional output.
pub const ISOTRIP_OUTPUT: u32 = 3;
/// Rust unwinding stopped at the ABI. Discard any provisional output.
pub const ISOTRIP_PANIC: u32 = 4;

/// An opaque cancellation handle. Release after all users return.
#[derive(Debug, Default)]
pub struct IsotripV1 {
    stop: isotrip::Cancellation,
}

/// Accept a complete reply before returning `ISOTRIP_OK`. The byte span is
/// valid only during this call. Return `ISOTRIP_ALLOC` or `ISOTRIP_OUTPUT` on
/// failure. Never unwind or jump across the boundary.
pub type IsotripReceiver = Option<extern "C" fn(*mut c_void, *const u8, usize) -> u32>;

fn guarded(f: impl FnOnce() -> u32 + UnwindSafe) -> u32 {
    catch_unwind(f).unwrap_or(ISOTRIP_PANIC)
}

/// Return the ABI major version.
#[unsafe(no_mangle)]
pub extern "C" fn isotrip_v1_abi_version() -> u32 {
    ISOTRIP_ABI
}

/// Allocate an owned handle or return NULL on failure. Release it once.
#[unsafe(no_mangle)]
pub extern "C" fn isotrip_v1_new() -> *mut IsotripV1 {
    catch_unwind(|| {
        let handle = IsotripV1::default();
        // SAFETY: IsotripV1 contains a nonzero-sized atomic flag.
        let raw = unsafe { alloc(Layout::new::<IsotripV1>()) }.cast::<IsotripV1>();
        if !raw.is_null() {
            // SAFETY: the new allocation has the exact size and alignment.
            unsafe { raw.write(handle) };
        }
        raw
    })
    .unwrap_or(ptr::null_mut())
}

/// Latch a stop request, including during a call on another thread.
///
/// # Safety
/// Pass NULL or a live handle. Keep it alive until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn isotrip_v1_cancel(handle: *const IsotripV1) -> u32 {
    guarded(|| {
        // SAFETY: the caller keeps the referenced handle live.
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return ISOTRIP_INVALID;
        };
        handle.stop.cancel();
        ISOTRIP_OK
    })
}

/// Release the handle. NULL is a no-op.
///
/// # Safety
/// Pass NULL or the pointer returned by `isotrip_v1_new` exactly once,
/// after all calls and callbacks using that handle have returned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn isotrip_v1_release(handle: *mut IsotripV1) -> u32 {
    guarded(|| {
        if !handle.is_null() {
            // SAFETY: new uses the global allocator with this exact layout.
            // The caller transfers exclusive ownership of a live handle.
            unsafe { drop(Box::from_raw(handle)) };
        }
        ISOTRIP_OK
    })
}

fn deliver(
    handle: &IsotripV1,
    command: &[u8],
    receive: extern "C" fn(*mut c_void, *const u8, usize) -> u32,
    context: *mut c_void,
) -> u32 {
    let reply = isotrip::execute(command, &handle.stop);
    match receive(context, reply.as_ptr(), reply.len()) {
        ISOTRIP_OK => ISOTRIP_OK,
        ISOTRIP_ALLOC => ISOTRIP_ALLOC,
        _ => ISOTRIP_OUTPUT,
    }
}

/// Deliver the engine's runtime capabilities through the receiver.
///
/// # Safety
/// Follow the handle and receiver lifetime rules of `isotrip_v1_execute`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn isotrip_v1_discover(
    handle: *const IsotripV1,
    receive: IsotripReceiver,
    context: *mut c_void,
) -> u32 {
    let command = br#"{"op":"discover"}"#;
    // SAFETY: the command is static. All other preconditions are inherited.
    unsafe { isotrip_v1_execute(handle, command.as_ptr(), command.len(), receive, context) }
}

/// Submit one command. The callback receives a length-delimited UTF-8
/// reply, including any refusal or structured cancellation diagnostic.
///
/// # Safety
/// Keep the handle live. Supply one contiguous readable allocation of
/// length bytes, immutable until return. NULL is valid for zero length.
/// Keep receive and its context valid for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn isotrip_v1_execute(
    handle: *const IsotripV1,
    command: *const u8,
    length: usize,
    receive: IsotripReceiver,
    context: *mut c_void,
) -> u32 {
    guarded(|| {
        // SAFETY: the caller keeps the referenced handle live.
        let (Some(handle), Some(receive)) = (unsafe { handle.as_ref() }, receive) else {
            return ISOTRIP_INVALID;
        };
        let bytes = if length == 0 {
            &[]
        } else if command.is_null() || length > isize::MAX as usize {
            return ISOTRIP_INVALID;
        } else {
            // SAFETY: the caller guarantees the immutable span. Its length
            // fits isize and the pointer is non-null and byte aligned.
            unsafe { slice::from_raw_parts(command, length) }
        };
        deliver(handle, bytes, receive, context)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwinding_returns_a_transport_failure() {
        assert_eq!(
            guarded(|| std::panic::resume_unwind(Box::new(()))),
            ISOTRIP_PANIC
        );
    }
}
