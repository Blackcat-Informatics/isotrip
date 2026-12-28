<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# isotrip command

`isotrip` converts files between RDF, data and document formats and
reports what each conversion loses. It reads and writes local files.

```sh
isotrip --version
isotrip convert FROM TO INPUT OUTPUT [LEDGER.json|LEDGER.trig] [--limit Quantity=COUNT]...
isotrip [--command-bytes N] [--cancel] COMMAND.json REPLY.json
```

`convert` prints the losses to standard error. Add a ledger path to save
them. The last form runs one JSON command and writes its complete reply.
Every form refuses an output path that exists.

Use `--command-bytes N` to bound the command file and the complete reply
separately. The default is 64 MiB. The reader takes at most one extra
byte to detect overflow. An oversized command or reply produces an
`E_LIMIT` diagnostic without products. A diagnostic can exceed the limit.

Use `--limit` once per quantity to set physical ceilings. For example,
`--limit Input=2097152 --limit Decoded=2097152` allows up to 2 MiB for
the file read and for decoded bytes. Unless a quantity is set, `Input`,
`Decoded` and `Product` are 1 MiB, so a conversion of opaque octets or
through a gzip layer refuses more than that with `E_LIMIT`. Use
`authority.limits` for the same settings in a command document. See the
[format exchange guide](../../examples/format-exchange.md) for details.

List the formats and routes with a discovery command.

```sh
printf '%s' '{"op":"discover"}' > command.json
isotrip command.json reply.json
```

## Publication

The command first writes each output to a new hidden file beside its target,
named `.isotrip-*.tmp`, which on Unix only its owner can read. It then gives
the file its target name by a hard link and removes the temporary name. The
link is one step that fails when the name is taken, so an existing file is
never replaced:

| Platform | Link call | A taken name |
| --- | --- | --- |
| Linux, macOS | `linkat` | refused, a symbolic link included |
| Windows | `CreateHardLinkW` | refused |
| WASI | `path_link` of the runtime | refused |

A filesystem without hard links, such as FAT, exFAT or some network mounts,
refuses the publication, and so does a WASI runtime that does not provide
the link. Write the output to a filesystem that has hard links, then copy it.

The command has no other route for such a filesystem. Claiming the target
with a new empty file and renaming the finished file onto the claim is not
safe: another process can remove the claim and create its own file before the
rename, which then replaces that file. The standard library offers no stable
rename that refuses a taken name.

## Interrupt

`SIGINT` on Unix and each console control event on Windows cancel the running
operation. The command then publishes nothing, removes its temporary files
and exits with status 1. An interrupt that arrives after the check before publication does not
stop it. A blocked read or write continues until it returns. Windows ends the
process when its console closes or the user session ends, which can leave a
temporary file. Ending the process by another signal or by force can leave
one too.

The `wasm32-wasip1` program is `isotrip.wasm`. Run it in a WASI runtime
and grant access to the directories that hold the files. WASI delivers no
interrupt signal, so the program cannot stop on an interrupt. Ending the
runtime can leave a temporary file beside the output.

Read the [command contract](https://github.com/Blackcat-Informatics/isotrip/blob/main/bindings/README.md#command-and-reply)
and the [document conversion guide](https://github.com/Blackcat-Informatics/isotrip/blob/main/integrations/README.md#document-conversion).
Use the program under the MIT License, the Apache License 2.0 or the
Mulan Permissive Software License, Version 2.
