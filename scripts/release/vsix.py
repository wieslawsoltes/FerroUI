#!/usr/bin/env python3
"""Verify, record, and publish installed VSIXs at the packaging and publication boundaries."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import xml.etree.ElementTree as ET
from pathlib import Path
from zipfile import BadZipFile, ZipFile

ROOT = Path(__file__).resolve().parents[2]
TARGETS = ("darwin-arm64", "linux-x64", "linux-arm64", "win32-x64", "win32-arm64")
EXTRA_TARGETS = ("darwin-x64",)
ALL_TARGETS = TARGETS + EXTRA_TARGETS
TOOLKIT_VERSION = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+(?:[-+][\w.-]+)*")
EXTENSION_VERSION = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+")


def read_identity():
    editor = ROOT / "editors" / "vscode"
    package = json.loads((editor / "package.json").read_text(encoding="utf-8"))
    lock = json.loads((editor / "package-lock.json").read_text(encoding="utf-8"))
    version = package["version"]
    if not EXTENSION_VERSION.fullmatch(version):
        raise ValueError(f"{version} is not a VSIX version")
    if lock["version"] != version or lock["packages"][""]["version"] != version:
        raise ValueError("The VS Code extension manifest and lockfile versions differ")
    return {field: package[field] for field in ("name", "publisher", "version")}


def verify_package(path, target, identity):
    with ZipFile(path) as archive:
        manifests = ("extension/package.json", "extension.vsixmanifest")
        for member in manifests:
            if archive.namelist().count(member) != 1:
                raise ValueError(f"{path.name} must contain exactly one {member}")
        package = json.loads(archive.read(manifests[0]))
        vsix = ET.fromstring(archive.read(manifests[1]))
    if any(package.get(key) != value for key, value in identity.items()):
        raise ValueError(f"{path.name} contains a different extension package identity")
    expected = {"Id": identity["name"], "Publisher": identity["publisher"],
                "Version": identity["version"], "TargetPlatform": target}
    actual = vsix.find("./{*}Metadata/{*}Identity")
    if actual is None or any(actual.get(key) != value for key, value in expected.items()):
        raise ValueError(f"{path.name} contains a different VSIX version, identity or target")


def package_name(version, target):
    return f"ferroui-designer-{version}-{target}.vsix"


def evidence(path, target, version, revision, identity):
    verify_package(path, target, identity)
    with path.open("rb") as package:
        digest = hashlib.file_digest(package, "sha256").hexdigest()
    return {"revision": revision, "version": version, "extension_version": identity["version"],
            "target": target, "sha256": digest}


def record(package, target, directory, version, revision, identity):
    verified = evidence(package, target, version, revision, identity)
    directory.mkdir()
    name = package_name(version, target)
    package.rename(directory / name)
    (directory / (name + ".json")).write_text(json.dumps(verified) + "\n", encoding="utf-8", newline="\n")
    (directory / (name + ".sha256")).write_text(
        f"{verified['sha256']}  {name}\n", encoding="utf-8", newline="\n"
    )


def verify(directory, version, revision, identity, targets=TARGETS):
    packages = {package_name(version, target): target for target in targets}
    expected = {name + suffix for name in packages for suffix in ("", ".sha256", ".json")}
    if {file.name for file in directory.iterdir()} != expected:
        raise ValueError("Expected one package, checksum and source record for every VS Code release target")
    for name, target in packages.items():
        verify_record(directory / name, target, version, revision, identity)


def verify_record(package, target, version, revision, identity):
    name = package.name
    verified = evidence(package, target, version, revision, identity)
    provenance = json.loads(package.with_name(name + ".json").read_text(encoding="utf-8"))
    if provenance != verified:
        raise ValueError(f"{name} does not match the tested package versions and source revision")
    checksum = package.with_name(name + ".sha256").read_text(encoding="utf-8")
    if checksum != f"{verified['sha256']}  {name}\n":
        raise ValueError(f"{name} has a different release checksum")
    return verified


def verify_replay(directory, target, revision, identity):
    files = list(directory.iterdir())
    records = [path for path in files if path.name.endswith(".vsix.json")]
    if len(records) != 1 or any(not path.is_file() or path.is_symlink() for path in files):
        raise ValueError("Expected one candidate VSIX with its checksum and source record")
    provenance = json.loads(records[0].read_text(encoding="utf-8"))
    version = provenance["version"]
    extension_version = provenance["extension_version"]
    if not TOOLKIT_VERSION.fullmatch(version) or not EXTENSION_VERSION.fullmatch(extension_version):
        raise ValueError("The candidate source record contains an invalid version")
    name = package_name(version, target)
    if {path.name for path in files} != {name, name + ".json", name + ".sha256"}:
        raise ValueError(f"Expected the candidate package and matching records for {target}")
    package = directory / name
    verified = verify_record(package, target, version, revision, {**identity, "version": extension_version})
    return {"path": str(package.resolve()), "sha256": verified["sha256"]}


def _vsce_command():
    suffix = ".cmd" if os.name == "nt" else ""
    local_bin = ROOT / "editors" / "vscode" / "node_modules" / ".bin" / f"vsce{suffix}"
    if local_bin.is_file():
        return [str(local_bin)]
    return ["npx", "--yes", "@vscode/vsce"]


def _ovsx_command():
    installed = shutil.which("ovsx")
    if installed:
        return [installed]
    return ["npx", "--yes", "ovsx"]


def publish(
    directory,
    version,
    revision,
    identity,
    *,
    marketplace=True,
    openvsx=True,
    dry_run=False,
    require_tokens=False,
    skip_duplicate=True,
    env=None,
    runner=subprocess.run,
    targets=TARGETS,
):
    verify(directory, version, revision, identity, targets=targets)
    active_env = dict(os.environ if env is None else env)
    is_prerelease = "-" in version
    packages = [(directory / package_name(version, target)).resolve() for target in targets]
    flags = [*(("--pre-release",) if is_prerelease else ()), *(("--skip-duplicate",) if skip_duplicate else ())]
    summary = {"prerelease": is_prerelease, "dry_run": dry_run, "marketplace": "disabled", "openvsx": "disabled"}
    cwd = ROOT / "editors" / "vscode"

    if marketplace:
        commands = [[*_vsce_command(), "publish", "--packagePath", str(pkg), *flags] for pkg in packages]
        if dry_run:
            for cmd in commands:
                print(f"[dry-run] marketplace: {' '.join(cmd)}")
            summary["marketplace"] = "dry-run"
        else:
            token = active_env.get("VSCE_PAT", "").strip()
            if not token:
                message = "Skipping VS Code Marketplace publish: VSCE_PAT is not set."
                if require_tokens:
                    raise ValueError(message)
                print(f"::notice::{message}")
                summary["marketplace"] = "skipped"
            else:
                pub_env = {**active_env, "VSCE_PAT": token}
                for cmd in commands:
                    result = runner(cmd, cwd=cwd, env=pub_env, check=False)
                    if result.returncode != 0:
                        raise RuntimeError(f"VS Code Marketplace publish failed for {cmd[3]} (exit {result.returncode})")
                summary["marketplace"] = "published"

    if openvsx:
        commands = [[*_ovsx_command(), "publish", str(pkg), *flags] for pkg in packages]
        if dry_run:
            for cmd in commands:
                print(f"[dry-run] openvsx: {' '.join(cmd)}")
            summary["openvsx"] = "dry-run"
        else:
            token = active_env.get("OVSX_PAT", "").strip()
            if not token:
                message = "Skipping Open VSX publish: OVSX_PAT is not set."
                if require_tokens:
                    raise ValueError(message)
                print(f"::notice::{message}")
                summary["openvsx"] = "skipped"
            else:
                pub_env = {**active_env, "OVSX_PAT": token}
                for cmd in commands:
                    result = runner(cmd, cwd=cwd, env=pub_env, check=False)
                    if result.returncode != 0:
                        raise RuntimeError(f"Open VSX publish failed for {cmd[2]} (exit {result.returncode})")
                summary["openvsx"] = "published"

    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    operation = parser.add_subparsers(dest="command", required=True)
    recorder = operation.add_parser("record")
    recorder.add_argument("package", type=Path)
    recorder.add_argument("target", choices=ALL_TARGETS)
    verifier = operation.add_parser("verify")
    publisher = operation.add_parser("publish", help="verify and publish release VSIXs to VS Code Marketplace and Open VSX")
    for command in (recorder, verifier, publisher):
        command.add_argument("directory", type=Path)
        command.add_argument("version")
        command.add_argument("revision")
    publisher.add_argument("--dry-run", action="store_true", help="verify packages and print planned publish commands without uploading")
    publisher.add_argument("--marketplace", action="store_true", help="publish to VS Code Marketplace")
    publisher.add_argument("--openvsx", action="store_true", help="publish to Open VSX")
    publisher.add_argument("--require-tokens", action="store_true", help="fail instead of skipping when VSCE_PAT/OVSX_PAT are unset")
    publisher.add_argument("--no-skip-duplicate", action="store_true", help="do not pass --skip-duplicate to vsce/ovsx")
    replay = operation.add_parser("replay", help="verify and locate one downloaded release candidate")
    replay.add_argument("directory", type=Path)
    replay.add_argument("target", choices=ALL_TARGETS)
    replay.add_argument("revision")
    args = parser.parse_args()
    if args.command != "replay" and not TOOLKIT_VERSION.fullmatch(args.version):
        parser.error("Expected the FerroUI toolkit version")
    try:
        identity = read_identity()
        if args.command == "replay":
            print(json.dumps(verify_replay(args.directory, args.target, args.revision, identity)))
        elif args.command == "record":
            record(args.package, args.target, args.directory, args.version, args.revision, identity)
        elif args.command == "verify":
            verify(args.directory, args.version, args.revision, identity)
        else:
            use_marketplace = args.marketplace or not args.openvsx
            use_openvsx = args.openvsx or not args.marketplace
            summary = publish(
                args.directory,
                args.version,
                args.revision,
                identity,
                marketplace=use_marketplace,
                openvsx=use_openvsx,
                dry_run=args.dry_run,
                require_tokens=args.require_tokens,
                skip_duplicate=not args.no_skip_duplicate,
            )
            print(json.dumps(summary))
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, BadZipFile, ET.ParseError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
