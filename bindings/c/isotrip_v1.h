// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0


#ifndef ISOTRIP_V1_H
#define ISOTRIP_V1_H

/* Generated from src/lib.rs with cbindgen. */

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

/**
 * Major ABI generation of the exported symbols.
 */
#define ISOTRIP_ABI 1

/**
 * The receiver accepted one full reply. Inspect its operation status.
 */
#define ISOTRIP_OK 0

/**
 * Invalid handle, input span or receiver.
 */
#define ISOTRIP_INVALID 1

/**
 * The receiver could not allocate space. Discard any provisional output.
 */
#define ISOTRIP_ALLOC 2

/**
 * The receiver failed. Discard any provisional output.
 */
#define ISOTRIP_OUTPUT 3

/**
 * Rust unwinding stopped at the ABI. Discard any provisional output.
 */
#define ISOTRIP_PANIC 4

/**
 * An opaque cancellation handle. Release after all users return.
 */
typedef struct IsotripV1 IsotripV1;

/**
 * Accept a complete reply before returning `ISOTRIP_OK`. The byte span is
 * valid only during this call. Return `ISOTRIP_ALLOC` or `ISOTRIP_OUTPUT` on
 * failure. Never unwind or jump across the boundary.
 */
typedef uint32_t (*IsotripReceiver)(void*, const uint8_t*, size_t);

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Return the ABI major version.
 */
uint32_t isotrip_v1_abi_version(void);

/**
 * Allocate an owned handle or return NULL on failure. Release it once.
 */
IsotripV1 *isotrip_v1_new(void);

/**
 * Latch a stop request, including during a call on another thread.
 *
 * # Safety
 * Pass NULL or a live handle. Keep it alive until this call returns.
 */
uint32_t isotrip_v1_cancel(const IsotripV1 *handle);

/**
 * Release the handle. NULL is a no-op.
 *
 * # Safety
 * Pass NULL or the pointer returned by `isotrip_v1_new` exactly once,
 * after all calls and callbacks using that handle have returned.
 */
uint32_t isotrip_v1_release(IsotripV1 *handle);

/**
 * Deliver the engine's runtime capabilities through the receiver.
 *
 * # Safety
 * Follow the handle and receiver lifetime rules of `isotrip_v1_execute`.
 */
uint32_t isotrip_v1_discover(const IsotripV1 *handle, IsotripReceiver receive, void *context);

/**
 * Submit one command. The callback receives a length-delimited UTF-8
 * reply, including any refusal or structured cancellation diagnostic.
 *
 * # Safety
 * Keep the handle live. Supply one contiguous readable allocation of
 * length bytes, immutable until return. NULL is valid for zero length.
 * Keep receive and its context valid for the duration of this call.
 */
uint32_t isotrip_v1_execute(const IsotripV1 *handle, const uint8_t *command, size_t length, IsotripReceiver receive, void *context);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* ISOTRIP_V1_H */
