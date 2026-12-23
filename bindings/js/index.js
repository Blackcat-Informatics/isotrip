// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import { Cancellation } from "./generated/isotrip.js";
export { default, Cancellation } from "./generated/isotrip.js";

/** Run one synchronous operation. Return the complete UTF-8 reply. */
export function execute(command, stop) {
    if (stop) return stop.execute(command);
    const local = new Cancellation();
    try {
        return local.execute(command);
    } finally {
        local.free();
    }
}

/** Submit one staged reply. Resolve only after the sink accepts and closes. */
export async function executeTo(command, sink, stop) {
    const writer = sink.getWriter();
    try {
        const cancelled = stop?.requested();
        const reply = execute(command, stop);
        await writer.write(reply);
        if (!cancelled && stop?.requested()) {
            throw new DOMException("delivery cancelled", "AbortError");
        }
        await writer.close();
    } catch (failure) {
        try {
            await writer.abort(failure);
        } catch (abortFailure) {
            throw new AggregateError([failure, abortFailure], "sink abort failed");
        }
        throw failure;
    } finally {
        writer.releaseLock();
    }
}
