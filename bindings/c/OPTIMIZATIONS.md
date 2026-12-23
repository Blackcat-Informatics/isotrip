<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-capi`

## Automatic

`isotrip_v1_execute` reads a contiguous immutable command buffer. The receiver
sees the complete reply as a pointer and byte count valid only during the
callback.

## Opt-in

Pass a context pointing to a destination that can consume the reply during the
callback. Return `ISOTRIP_OK` only after accepting it all. Report allocation
or output failures explicitly.

## Maximum throughput

Pass existing UTF-8 command bytes with their exact length. Process the
borrowed reply directly when the destination can accept a length-delimited
span.

## Minimum memory

Copy only what must survive the callback. Release each handle exactly once
after all calls and callbacks using it have returned. Keep command storage
live and immutable until execution returns.

## Trade-offs

The callback receives a fully staged reply, including a possible refusal.
Retaining its pointer after return is invalid. Cancellation is latched on the
handle, so independent cancellation scopes need separate handles.
