# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0
# Policy: release 1

"""Check a coordinated release, build its command archives, collect and compare its files."""

import argparse
import base64
from fnmatch import fnmatchcase
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib
import urllib.error
import urllib.request
import urllib.parse

ROOT = Path(__file__).resolve().parents[1]
VERIFIED = ROOT / "target/verified"
REPOSITORY = "Blackcat-Informatics/isotrip"
# The workflow that checks every push to main.
CI = "rust.yml"
NPM = "isotrip"
PYPI = "isotrip"
# The destinations that a run compares with the built files after the crates.
UPLOADS = ("npm", "pypi", "github")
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
        if member == "crates/isotrip-format-spec":
            require(name == "isotrip-format-spec" and package["publish"] is False
                    and package["version"] == {"workspace": True},
                    "Keep the format publisher versioned and unpublished")
            continue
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
    require((py["name"], py["version"]) == (PYPI, version), "Check the PyPI identity")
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


def release_tag(version):
    """Return the tag that a publishing run of the dispatched target starts from."""
    return f"v{version}-rust" if destination() == "rust" else f"v{version}"


def check_source(version, publish):
    if not publish:
        return
    env = os.environ
    tag = release_tag(version)
    require(env.get("GITHUB_REPOSITORY") == REPOSITORY
            and env.get("GITHUB_EVENT_NAME") == "workflow_dispatch"
            and env.get("GITHUB_REF") == f"refs/tags/{tag}",
            f"Dispatch publication from the {tag} tag in {REPOSITORY}")
    sha = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    require(sha == env["GITHUB_SHA"], "Checkout differs from the dispatched commit")
    subprocess.run(["git", "merge-base", "--is-ancestor", sha, "origin/main"], check=True)


def read_ci(commit):
    """Return whether the CI workflow passed in its run for the push of a commit to main,
    and what GitHub lists as that run.

    A pull request can change the workflow that checks it, so only a push to main counts.
    GitHub runs the workflow for the last commit of a push only.
    """
    runs = json.loads(subprocess.check_output([
        "gh", "run", "list", "--repo", REPOSITORY, "--workflow", CI, "--commit", commit,
        "--branch", "main", "--event", "push", "--limit", "1",
        "--json", "conclusion,event,headBranch,headSha"]))
    passed = len(runs) == 1 and (runs[0]["event"], runs[0]["headBranch"], runs[0]["headSha"],
                                 runs[0]["conclusion"]) == ("push", "main", commit, "success")
    return passed, runs


def check_ci(commit):
    """Require a successful run of the CI workflow for the push of a commit to main."""
    passed, _ = read_ci(commit)
    require(passed, f"{CI} has not passed in the run for the push of {commit} to main")


def report_ci(commit):
    """Print what the publishing check reads for a commit, and require nothing of it."""
    passed, runs = read_ci(commit)
    print(f"{CI} {'passed' if passed else 'has not passed'} in the run for the push of "
          f"{commit} to main. GitHub lists {json.dumps(runs)}", flush=True)


def digest(path, algorithm="sha256"):
    return hashlib.new(algorithm, path.read_bytes()).hexdigest()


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


def prepare_reader():
    """Use the staged CI bundle or build from the installed compiler distribution."""
    dist = ROOT / "blood/dist"
    files = ("LICENSE", "THIRD-PARTY-NOTICES.md", "UNICODE-LICENSE.txt")
    if all((dist / name).is_file() for name in ("reader.wasm", *files)):
        return
    compiler = shutil.which("blood")
    require(compiler is not None, "Install Blood 0.0.23 with its license files to build the reader")
    folder = Path(compiler).resolve().parent
    dist.mkdir(exist_ok=True)
    for name in files:
        shutil.copyfile(folder / name, dist / name)
    subprocess.run([compiler, "pkg", "fetch"], cwd=ROOT / "blood", check=True)
    subprocess.run([compiler, "build", "bridge", "--target", "wasm32-unknown-unknown",
                    "--emit", "cdylib", "--opt", "s", "-o", "dist/reader.wasm"],
                   cwd=ROOT / "blood", check=True)


def publisher_guide(archive, name):
    """Resolve guide links at the exact source revision in the archive."""
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    base = f"https://github.com/{REPOSITORY}/blob/{revision}/examples/format-spec/"
    source = ROOT / "examples/format-spec/README.md"
    def link(match):
        return "](" + urllib.parse.urljoin(base, match[1]) + ")"
    guide = re.sub(r"\]\(([^)]+)\)", link, source.read_text(encoding="utf-8")).encode()
    entry = tarfile.TarInfo(f"{name}/publisher.md")
    entry.size = len(guide)
    archive.addfile(entry, io.BytesIO(guide))


def archive_command(program, version, target, directory, publisher=None):
    """Pack the program, the license texts and the README for one target."""
    name = f"isotrip-{version}-{target}"
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{name}.tar.gz"
    with tarfile.open(path, "w:gz") as archive:
        for source in (program, *(ROOT / text for text in LICENSES),
                       ROOT / "bindings/cli/README.md"):
            archive.add(source, f"{name}/{source.name}")
        if publisher is not None:
            archive.add(ROOT / "tools/annotations.mjs", f"{name}/annotations.mjs")
            archive.add(publisher, f"{name}/isotrip-format-spec")
            for file in ("reader.wasm", "LICENSE", "THIRD-PARTY-NOTICES.md", "UNICODE-LICENSE.txt"):
                archive.add(ROOT / "blood/dist" / file, f"{name}/blood/dist/{file}")
            settings = dict(line.split("\t", 1) for line in
                            (ROOT / "crates/isotrip-format-spec/src/publisher.profile").read_text().splitlines() if "\t" in line)
            for file in [settings["entry"], *settings["assets"].split()]:
                asset = ROOT / "blood/web" / file
                require(asset.is_file() and not asset.is_symlink(), f"Missing regular asset {file}")
                archive.add(asset, f"{name}/blood/web/{file}")
            archive.add(ROOT / "examples/format-spec/ingest.py", f"{name}/ingest.py")
            archive.add(ROOT / "spec/formats/agent-tools.schema.json", f"{name}/agent-tools.schema.json")
            publisher_guide(archive, name)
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
    publisher = None
    if not suffix:
        prepare_reader()
        subprocess.run(["cargo", "build", "--locked", "--release", "-p", "isotrip-format-spec",
                        "--target", target, "--target-dir", output], check=True)
        publisher = program.with_name("isotrip-format-spec")
    archive = archive_command(program, version, target, ROOT / "target/command", publisher)
    if publisher and run:
        with tempfile.TemporaryDirectory() as temp:
            with tarfile.open(archive) as release_file:
                release_file.extractall(temp, filter="data")
            command = Path(temp) / f"isotrip-{version}-{target}/isotrip-format-spec"
            subprocess.run([command, "preview", "publisher.md"], cwd=command.parent, check=True)
            require((command.parent / "preview/preview.html").is_file(), "Missing preview")
            preview = command.parent / "preview"
            native = dict(os.environ, PATH="")
            subprocess.run([command, "query", "list"], cwd=preview, env=native, check=True)
            pin = subprocess.check_output([command, "export", "--out", "snapshot"],
                                          cwd=preview, env=native, text=True).strip()
            subprocess.run([command, "verify", "snapshot", "--pin", pin],
                           cwd=preview, env=native, check=True)
    print(archive)


def package_files(registry, version):
    """Return the filename patterns of the files that a package registry receives."""
    return {"npm": [f"{NPM}-{version}.tgz"], "pypi": [f"{PYPI}-{version}-*.whl"]}[registry]


def release_files(names, version, target):
    """Return one filename pattern for each file that a release target attests."""
    patterns = [SBOM]
    if target in {"all", "rust"}:
        patterns += [f"{name}-{version}.crate" for name in names]
    if target in {"all", "bindings"}:
        patterns += package_files("npm", version) + package_files("pypi", version)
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
        print(f"Verified existing {name} {version}", file=sys.stderr)


def pending_crates(names, version):
    """Return the crates that crates.io lacks, after the checks that precede an upload.

    The attested archives carry the license terms and the package guides. Every crate that
    Cargo packaged in this job is an attested file. A crate that the registry holds at this
    version is the attested file and is not yanked.
    """
    require(os.environ.get("RELEASE_TARGET") in {"rust", "all"},
            "The crates.io checks require the rust or all target")
    verify_archives(names, version, VERIFIED)
    for directory in (VERIFIED, package_directory()):
        check_attested(names, version, directory, VERIFIED / SUMS)
    return list(pending(names, version, VERIFIED))


def fetch(url):
    """Return what a registry answers, or nothing where it does not know the version.

    Any other failure stops the run, so an outage never reads as an absent version.
    """
    request = urllib.request.Request(url, headers={"User-Agent": "release-check"})
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.read()
    except urllib.error.HTTPError as error:
        require(error.code == 404, f"{url} returned {error.code}")
        return b""


def served(registry, version, get=fetch):
    """Return the digest that a package registry states for each file of a version."""
    if registry == "npm":
        answer = get(f"https://registry.npmjs.org/{NPM}/{version}")
        if not answer:
            return {}
        algorithm, value = json.loads(answer)["dist"]["integrity"].split("-", 1)
        require(algorithm == "sha512", f"npm states a {algorithm} digest for {NPM}")
        return {f"{NPM}-{version}.tgz": base64.b64decode(value).hex()}
    answer = get(f"https://pypi.org/pypi/{PYPI}/{version}/json")
    files = json.loads(answer)["urls"] if answer else []
    require(not any(file["yanked"] for file in files), f"{PYPI} {version} is yanked")
    return {file["filename"]: file["digests"]["sha256"] for file in files}


def downloaded(directory):
    """Return the digest of each file that a download of the GitHub release left."""
    return {path.name: digest(path) for path in sorted(directory.iterdir())}


def lacking(registry, version, directory, held):
    """Return the built files that a destination lacks.

    A file that it holds must be the built one, so a repeated run uploads only what is
    missing and a released version never stands for other contents.
    """
    names = sorted(path.name for path in directory.iterdir())
    if registry != "github":
        found = []
        for pattern in package_files(registry, version):
            matches = [name for name in names if fnmatchcase(name, pattern)]
            require(len(matches) == 1, f"Expected one file {pattern}, found {matches}")
            found += matches
        names = found
    algorithm = "sha512" if registry == "npm" else "sha256"
    for name, value in held.items():
        require(name in names and value == digest(directory / name, algorithm),
                f"{registry} holds a {name} that this run did not build")
    return [name for name in names if name not in held]


def verify(registry, version, directory, read, attempts=40, pause=15):
    """Wait until a destination holds every built file with the digest that was built.

    The reader returns what the destination holds now. A file with other contents stops
    the run at once.
    """
    for attempt in range(attempts):
        waiting = lacking(registry, version, directory, read())
        if not waiting:
            print(f"{registry} holds the built files of {version}")
            return
        if attempt + 1 < attempts:
            time.sleep(pause)
    raise SystemExit(f"{registry} still lacks {waiting}")


def cargo(names, dry_run):
    command = ["cargo", "publish", "--locked", "--registry", "crates-io"]
    if dry_run:
        command.append("--dry-run")
    for name in names:
        command.extend(["-p", name])
    subprocess.run(command, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=(
        "check", "tag", "rust", "command", "collect", "pending", "verify"))
    parser.add_argument("--publish", action="store_true")
    parser.add_argument("--ci", action="store_true",
                        help="print the CI run for the push of the dispatched commit to main")
    parser.add_argument("--registry", choices=("crates", *UPLOADS),
                        help="destination that pending and verify compare with the built files")
    parser.add_argument("--served", type=Path,
                        help="directory with the files of a download of the GitHub release")
    parser.add_argument("--target", choices=COMMAND_TARGETS, help="platform of the command")
    parser.add_argument("--run", action="store_true",
                        help="run the built command and check its version")
    args = parser.parse_args()
    if (args.operation == "command") != bool(args.target) or (args.run and not args.target):
        parser.error("command requires --target, and only command accepts --target and --run")
    if args.ci and args.operation != "check":
        parser.error("only check accepts --ci")
    if (args.operation in {"pending", "verify"}) != bool(args.registry):
        parser.error("pending and verify require --registry, and only they accept it")
    if (args.operation, args.registry) == ("verify", "crates"):
        parser.error("rust --publish reads the crates after their upload")
    if (args.registry == "github") != bool(args.served):
        parser.error("--served names the downloaded files of the github registry, and only it")
    os.chdir(ROOT)
    version, names = release()
    check_source(version, args.publish)
    if args.ci:
        report_ci(os.environ["GITHUB_SHA"])
    if args.operation == "check" and args.publish:
        check_ci(os.environ["GITHUB_SHA"])
    if args.operation not in {"pending", "tag"}:  # Their output is a list of names or a tag.
        print(f"v{version} for {NPM}, PyPI {PYPI} and {', '.join(names)}", flush=True)
    if args.operation == "tag":
        print(release_tag(version))
    elif args.operation == "command":
        build_command(version, args.target, args.run)
    elif args.operation == "collect":
        collect(release_files(names, version, destination()), ROOT / "target/incoming", VERIFIED)
    elif args.registry == "crates":
        for name in pending_crates(names, version):
            print(name)
    elif args.operation in {"pending", "verify"}:
        if args.registry == "github":
            read, attempts = (lambda: downloaded(args.served)), 1
        else:
            read, attempts = (lambda: served(args.registry, version)), 40
        if args.operation == "verify":
            verify(args.registry, version, VERIFIED, read, attempts)
        else:
            for name in lacking(args.registry, version, VERIFIED, read()):
                print(name)
    elif args.operation == "rust":
        if args.publish:
            remaining = pending_crates(names, version)
            if remaining:
                cargo(remaining, False)
                missing = list(pending(remaining, version, VERIFIED))
                require(not missing, f"Check registry propagation for {missing}")
        else:
            cargo(names, True)
            verify_archives(names, version, package_directory())


if __name__ == "__main__":
    main()
