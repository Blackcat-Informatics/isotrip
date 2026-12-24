<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# isotrip command

`isotrip` converts files between RDF, data and document formats and
reports what each conversion loses. It reads and writes local files.

```sh
isotrip --version
isotrip convert FROM TO INPUT OUTPUT [LEDGER.json|LEDGER.trig]
isotrip [--cancel] COMMAND.json REPLY.json
```

`convert` prints the losses to standard error. Add a ledger path to save
them. The last form runs one JSON command and writes its complete reply.
Every form refuses an output path that exists.

List the formats and routes with a discovery command.

```sh
printf '%s' '{"op":"discover"}' > command.json
isotrip command.json reply.json
```

The `wasm32-wasip1` program is `isotrip.wasm`. Run it in a WASI runtime
and grant access to the directories that hold the files. WASI delivers no
interrupt signal, so the program cannot stop on an interrupt. Ending the
runtime can leave a temporary file beside the output.

Read the [command contract](https://github.com/Blackcat-Informatics/isotrip/blob/main/bindings/README.md#command-and-reply)
and the [document conversion guide](https://github.com/Blackcat-Informatics/isotrip/blob/main/integrations/README.md#document-conversion).
Use the program under the MIT License, the Apache License 2.0 or the
Mulan Permissive Software License, Version 2.
