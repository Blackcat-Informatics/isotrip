// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import init, { Cancellation, execute, executeTo } from "@blackcat-informatics/isotrip";

const binary = new URL(import.meta.resolve("@blackcat-informatics/isotrip/isotrip.wasm"));
await init({ module_or_path: Uint8Array.from(readFileSync(binary)) });
const input = readFileSync(0);
const stop = new Cancellation();
try {
    if (process.argv.includes("--cancel")) stop.cancel();
    const reply = execute(input, stop);
    if (process.argv.includes("--sinks")) {
        const accepted = Promise.withResolvers<void>();
        const started = Promise.withResolvers<void>();
        let closed = false;
        const sink = new WritableStream<Uint8Array>({
            write(chunk) {
                assert.deepEqual(chunk, reply);
                started.resolve();
                return accepted.promise;
            },
            close() { closed = true; },
        });
        const delivery = executeTo(input, sink, stop);
        await started.promise;
        assert.equal(sink.locked, true);
        assert.equal(closed, false);
        accepted.resolve();
        await delivery;
        assert.equal(closed, true);
        assert.equal(sink.locked, false);

        const failed = new WritableStream<Uint8Array>({
            write() { throw new Error("no space"); },
        });
        await assert.rejects(executeTo(input, failed, stop), /no space/);
        assert.equal(failed.locked, false);

        let discarded = false;
        const aborted = new WritableStream<Uint8Array>({
            write() { stop.cancel(); },
            abort() { discarded = true; },
        });
        await assert.rejects(executeTo(input, aborted, stop), { name: "AbortError" });
        assert.equal(discarded, true);
        assert.equal(aborted.locked, false);
    }
    if (process.argv.includes("--integer")) {
        const tree = Buffer.from(JSON.parse(new TextDecoder().decode(reply)).source, "hex");
        const value = JSON.parse(tree.toString())[3];
        assert.equal(value, "9007199254740993");
        assert.equal(BigInt(value), 9007199254740993n);
    }
    process.stdout.write(reply);
} finally {
    stop.free();
}
