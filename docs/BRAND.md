<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# isotrip artwork

Write **isotrip** in lowercase. The [logo](isotrip-logo.svg) shows a black cat
holding the arrow from a table to a document marked with braces. The return
arrow represents recovery of the source. The [CSV example](../examples/csv.md)
explains when a receiver can recover the original bytes.

Keep the cat and its white glow intact on light and dark backgrounds.
The `service-round-trip` group contains the two files and arrows.
See the [source and license notices](../PROVENANCE.md#brand-artwork).

## Sharing card

The [editable card](social-preview.svg) includes the logo so it renders
on its own. When changing the logo, copy the complete `isotrip-logo` group
and its styles and filter into the card. Keep the placement transform
outside the group.

Install DejaVu Sans and the librsvg command-line tools. From the repository
root, rebuild the [PNG](social-preview.png) with this command.

```sh
rsvg-convert -w 1280 -h 640 docs/social-preview.svg -o docs/social-preview.png
```

To publish the card on GitHub, upload the PNG under **Settings → Social preview**.
The [README](../README.md) links directly to the PNG on the current branch.
