# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check the generated public header, versioned signatures and dynamic library."""

from pathlib import Path
import re
import subprocess
import sys
import tomllib


def check(library: str) -> None:
    root = Path(__file__).resolve().parent
    package = tomllib.loads((root / "Cargo.toml").read_text())["package"]
    major = package["version"].split(".")[0]
    header = root / f"isotrip_v{major}.h"
    subprocess.run(
        ["cbindgen", "--verify", "-c", "cbindgen.toml", "-o", header, "src/lib.rs"],
        cwd=root, check=True,
    )
    declarations = [
        line for line in header.read_text().splitlines()
        if line.startswith(("typedef ", "#define ISOTRIP_", "uint32_t ", "IsotripV"))
        and not line.endswith("_H")
    ]
    snapshot = root / f"abi-v{major}.txt"
    expected = [s for s in snapshot.read_text().splitlines() if s and not s.startswith("//")]
    if declarations != expected or f"#define ISOTRIP_ABI {major}" not in declarations:
        raise SystemExit(f"C ABI major or signatures differ from {snapshot}")
    public = set(re.findall(r"\b(isotrip_v\d+_\w+)\(", "\n".join(declarations)))
    exports = subprocess.check_output(
        ["nm", "-D", "--defined-only", "--format=posix", library], text=True,
    )
    actual = {line.split()[0] for line in exports.splitlines()}
    if public != actual:
        raise SystemExit(f"missing exports {public - actual}, unexpected exports {actual - public}")


if __name__ == "__main__":
    check(sys.argv[1])
