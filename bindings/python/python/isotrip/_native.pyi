# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

class Cancellation:
    def cancel(self) -> None: ...

def execute(command: bytes, stop: Cancellation | None = None) -> bytes: ...
