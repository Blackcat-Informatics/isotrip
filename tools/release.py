# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check a coordinated release and select its Rust registry packages."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tomllib
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
REPOSITORY = "Blackcat-Informatics/isotrip"
NPM = "isotrip"


def manifest(path):
    return tomllib.loads((ROOT / path).read_text(encoding="utf-8"))


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def release():
    workspace = manifest("Cargo.toml")["workspace"]
    version = workspace["package"]["version"]
    require(re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version),
            "Use a three-part release version")
    require(workspace["package"]["publish"] == ["crates-io"], "Expected crates.io only")
    names = []
    for member in workspace["members"]:
        package = manifest(f"{member}/Cargo.toml")["package"]
        name = package["name"]
        require(member == f"crates/{name}" and re.fullmatch("isotrip(?:-[a-z]+)?", name),
                f"Unexpected release crate {member}")
        require(package["version"] == package["publish"] == {"workspace": True},
                f"{name} must inherit the release version and registry")
        names.append(name)
    require("isotrip" in names, "Missing public operation library")
    for name, dep in workspace["dependencies"].items():
        if isinstance(dep, dict) and "path" in dep:
            require(name in names and dep.get("version") == f"={version}",
                    f"Update the workspace pin for {name}")
    for member in ("cli", "python", "js"):
        package = manifest(f"bindings/{member}/Cargo.toml")["package"]
        require(package["version"] == version, f"Update the {member} binding version")
    py = manifest("bindings/python/pyproject.toml")["project"]
    require((py["name"], py["version"]) == ("isotrip", version), "Check the PyPI identity")
    js = ROOT / "bindings/js"
    pkg = json.loads((js / "package.json").read_bytes())
    lock = json.loads((js / "package-lock.json").read_bytes())
    for document in (pkg, lock, lock["packages"][""]):
        require((document["name"], document["version"]) == (NPM, version),
                "Check the npm identity and lockfile")
    require(pkg["repository"]["url"] == f"git+https://github.com/{REPOSITORY}.git",
            "Check the npm provenance repository")
    return version, names


def check_source(version, publish):
    if not publish:
        return
    env = os.environ
    target = env.get("RELEASE_TARGET", "all")
    require(target in {"all", "rust", "bindings"}, "Unknown release target")
    tag = f"v{version}-rust" if target == "rust" else f"v{version}"
    require(env.get("GITHUB_REPOSITORY") == REPOSITORY
            and env.get("GITHUB_EVENT_NAME") == "workflow_dispatch"
            and env.get("GITHUB_REF") == f"refs/tags/{tag}",
            f"Dispatch publication from the {tag} tag in {REPOSITORY}")
    sha = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    require(sha == env["GITHUB_SHA"], "Checkout differs from the dispatched commit")
    subprocess.run(["git", "merge-base", "--is-ancestor", sha, "origin/main"], check=True)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_archives(names, version, directory):
    """Check the crate set, license terms and package guides in the Cargo archives."""
    expected = {f"{name}-{version}.crate" for name in names}
    require({p.name for p in directory.glob("*.crate")} == expected,
            f"Expected exactly the release crates under {directory}")
    for name in sorted(names):
        filename = f"{name}-{version}.crate"
        with tarfile.open(directory / filename) as archive:
            files = [ROOT / filename_part for filename_part in ("LICENSE-APACHE", "LICENSE-MIT", "LICENSE-MULAN")]
            files.append(ROOT / "crates" / name / "OPTIMIZATIONS.md")
            for source in files:
                path = f"{Path(filename).stem}/{source.name}"
                require(path in archive.getnames(), f"Missing {path} in {filename}")
                entry = archive.extractfile(path)
                require(entry and entry.read() == source.read_bytes(),
                        f"Check {source.name} in {filename}")


def pending(names, version, directory):
    """Resume only when an existing version matches the verified archive exactly."""
    for name in names:
        url = f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}"
        with urllib.request.urlopen(url, timeout=30) as index:
            versions = {entry["vers"]: entry for entry in map(json.loads, index)}
        require("0.0.0" in versions, f"Missing bootstrap for {name}")
        if version not in versions:
            yield name
            continue
        archive = directory / f"{name}-{version}.crate"
        record = versions[version]
        require(not record["yanked"] and record["cksum"] == digest(archive),
                f"{name} {version} is yanked or differs from the verified package")
        print(f"Verified existing {name} {version}")


def cargo(names, dry_run):
    command = ["cargo", "publish", "--locked", "--registry", "crates-io"]
    if dry_run:
        command.append("--dry-run")
    for name in names:
        command.extend(["-p", name])
    subprocess.run(command, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=("check", "rust"))
    parser.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    os.chdir(ROOT)
    version, names = release()
    check_source(version, args.publish)
    print(f"v{version} for {NPM}, PyPI isotrip and {', '.join(names)}", flush=True)
    if args.operation == "rust":
        if args.publish:
            require(os.environ.get("RELEASE_TARGET") in {"rust", "all"},
                    "Rust publication requires the rust or all target")
            verified = ROOT / "target/verified"
            verify_archives(names, version, verified)
            remaining = list(pending(names, version, verified))
            if remaining:
                cargo(remaining, False)
                missing = list(pending(remaining, version, verified))
                require(not missing, f"Check registry propagation for {missing}")
        else:
            cargo(names, True)
            metadata = json.loads(subprocess.check_output([
                "cargo", "metadata", "--locked", "--no-deps", "--format-version", "1",
            ]))
            verify_archives(names, version, Path(metadata["build_directory"]) / "package/tmp-crate")


if __name__ == "__main__":
    main()
