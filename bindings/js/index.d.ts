// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import type { Cancellation } from "./generated/isotrip.js";
export { default, Cancellation } from "./generated/isotrip.js";

export declare function execute(command: Uint8Array, stop?: Cancellation): Uint8Array;
export declare function executeTo(
    command: Uint8Array, sink: WritableStream<Uint8Array>, stop?: Cancellation
): Promise<void>;
