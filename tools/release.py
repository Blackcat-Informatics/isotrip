# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check a coordinated release, build its command archives and collect its files."""

import argparse
from fnmatch import fnmatchcase
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tomllib
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
REPOSITORY = "Blackcat-Informatics/isotrip"
NPM = "isotrip"
SBOM = "isotrip.spdx.json"
SUMS = "SHA256SUMS"
LICENSES = ("LICENSE-APACHE", "LICENSE-MIT", "LICENSE-MULAN")
DESTINATIONS = ("all", "bindings", "rust", "github")
COMMAND_TARGETS = (
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "wasm32-wasip1",
)
WASI_VERSION = """
import { readFile } from 'node:fs/promises';
import { WASI } from 'node:wasi';
const wasi = new WASI({ version: 'preview1', args: ['isotrip', '--version'] });
const program = await WebAssembly.compile(await readFile(process.argv[1]));
process.exitCode = wasi.start(await WebAssembly.instantiate(program, wasi.getImportObject()));
"""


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


def destination():
    """Return the dispatched release target."""
    target = os.environ.get("RELEASE_TARGET", "all")
    require(target in DESTINATIONS, "Unknown release target")
    return target


def check_source(version, publish):
    if not publish:
        return
    env = os.environ
    tag = f"v{version}-rust" if destination() == "rust" else f"v{version}"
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
            files = [ROOT / license_name for license_name in LICENSES]
            files.append(ROOT / "crates" / name / "OPTIMIZATIONS.md")
            for source in files:
                path = f"{Path(filename).stem}/{source.name}"
                require(path in archive.getnames(), f"Missing {path} in {filename}")
                entry = archive.extractfile(path)
                require(entry and entry.read() == source.read_bytes(),
                        f"Check {source.name} in {filename}")


def package_directory():
    """Return the directory where a Cargo publication rehearsal leaves its archives."""
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--no-deps", "--format-version", "1",
    ]))
    return Path(metadata["build_directory"]) / "package/tmp-crate"


def check_command(program, version):
    """Require the built command to report the release version. Node runs a WASI program."""
    command = [program, "--version"]
    if program.suffix == ".wasm":
        command = ["node", "--no-warnings", "--input-type=module", "-e", WASI_VERSION, program]
    reported = subprocess.check_output(command, text=True)
    require(reported == f"isotrip {version}\n", f"{program} reported {reported!r}, not {version}")


def archive_command(program, version, target, directory):
    """Pack the program, the license texts and the README for one target."""
    name = f"isotrip-{version}-{target}"
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{name}.tar.gz"
    with tarfile.open(path, "w:gz") as archive:
        for source in (program, *(ROOT / text for text in LICENSES),
                       ROOT / "bindings/cli/README.md"):
            archive.add(source, f"{name}/{source.name}")
    return path


def build_command(version, target, run):
    """Build the command for one target, check its version on request and archive it."""
    output = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    subprocess.run([
        "cargo", "build", "--locked", "--release", "--manifest-path", "bindings/Cargo.toml",
        "-p", "isotrip-cli", "--target", target, "--target-dir", output,
    ], check=True)
    suffix = ".wasm" if target.startswith("wasm32-") else ""
    program = output / target / "release" / f"isotrip{suffix}"
    if run:
        check_command(program, version)
    print(archive_command(program, version, target, ROOT / "target/command"))


def release_files(names, version, target):
    """Return one filename pattern for each file that a release target attests."""
    patterns = [SBOM]
    if target in {"all", "rust"}:
        patterns += [f"{name}-{version}.crate" for name in names]
    if target in {"all", "bindings"}:
        patterns += [f"{NPM}-{version}.tgz", f"isotrip-{version}-*.whl"]
    if target in {"all", "github"}:
        patterns += [f"isotrip-{version}-{triple}.tar.gz" for triple in COMMAND_TARGETS]
    return patterns


def collect(patterns, incoming, directory):
    """Gather exactly the expected files from the build jobs and list their digests."""
    files = sorted((path for path in incoming.rglob("*") if path.is_file()),
                   key=lambda path: path.name)
    for pattern in patterns:
        found = [path.name for path in files if fnmatchcase(path.name, pattern)]
        require(len(found) == 1, f"Expected one {pattern}, found {found}")
    extra = [path.name for path in files
             if not any(fnmatchcase(path.name, pattern) for pattern in patterns)]
    require(not extra, f"Unexpected release files {extra}")
    directory.mkdir(parents=True)
    for path in files:
        shutil.copyfile(path, directory / path.name)
    sums = "".join(f"{digest(path)}  {path.name}\n" for path in files)
    (directory / SUMS).write_text(sums, encoding="utf-8")
    print(sums, end="")


def check_attested(names, version, directory, sums):
    """Require every crate archive in a directory to be a file that the release attests."""
    attested = set(sums.read_text(encoding="utf-8").splitlines())
    for name in names:
        path = directory / f"{name}-{version}.crate"
        require(path.is_file(), f"Missing {path}")
        require(f"{digest(path)}  {path.name}" in attested, f"{path} is not an attested file")


def registry_versions(name):
    """Return the crates.io index entries of a package by version. An unknown package has none."""
    url = f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}"
    try:
        with urllib.request.urlopen(url, timeout=30) as index:
            return {entry["vers"]: entry for entry in map(json.loads, index)}
    except urllib.error.HTTPError as error:
        if error.code != 404:
            raise
        return {}


def registered(names):
    """Require the 0.0.0 registration of every package and return each package's index entries."""
    entries = {name: registry_versions(name) for name in names}
    missing = sorted(name for name, versions in entries.items() if "0.0.0" not in versions)
    require(not missing,
            f"No 0.0.0 registration on crates.io for {', '.join(missing)}. "
            "Register each package and its trusted publisher as docs/releases.md describes.")
    return entries


def pending(names, version, directory):
    """Resume only when an existing version matches the verified archive exactly."""
    for name, versions in registered(names).items():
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
    parser.add_argument("operation", choices=("check", "rust", "command", "collect"))
    parser.add_argument("--publish", action="store_true")
    parser.add_argument("--target", choices=COMMAND_TARGETS, help="platform of the command")
    parser.add_argument("--run", action="store_true",
                        help="run the built command and check its version")
    args = parser.parse_args()
    if (args.operation == "command") != bool(args.target) or (args.run and not args.target):
        parser.error("command requires --target, and only command accepts --target and --run")
    os.chdir(ROOT)
    version, names = release()
    check_source(version, args.publish)
    print(f"v{version} for {NPM}, PyPI isotrip and {', '.join(names)}", flush=True)
    if args.operation == "command":
        build_command(version, args.target, args.run)
    elif args.operation == "collect":
        collect(release_files(names, version, destination()),
                ROOT / "target/incoming", ROOT / "target/verified")
    elif args.operation == "rust":
        if args.publish:
            require(os.environ.get("RELEASE_TARGET") in {"rust", "all"},
                    "Rust publication requires the rust or all target")
            verified = ROOT / "target/verified"
            verify_archives(names, version, verified)
            for directory in (verified, package_directory()):
                check_attested(names, version, directory, verified / SUMS)
            remaining = list(pending(names, version, verified))
            if remaining:
                cargo(remaining, False)
                missing = list(pending(remaining, version, verified))
                require(not missing, f"Check registry propagation for {missing}")
        else:
            registered(names)
            cargo(names, True)
            verify_archives(names, version, package_directory())


if __name__ == "__main__":
    main()
