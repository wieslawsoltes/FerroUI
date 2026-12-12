#!/usr/bin/env python3
"""Code-sign, notarize, and verify bundled native VSIX helpers on macOS and Windows."""

import argparse
import base64
import json
import os
import secrets
import shutil
import subprocess
import tempfile
from pathlib import Path
from zipfile import ZipFile

HELPERS = ("ferroui-xaml-lsp", "ferroui-designer-preview")
SUPPORTED_TARGETS = (
    "darwin-arm64",
    "darwin-x64",
    "linux-x64",
    "linux-arm64",
    "win32-x64",
    "win32-arm64",
)
DEFAULT_TIMESTAMP_URL = "http://timestamp.digicert.com"


def helper_names(target: str) -> tuple[str, ...]:
    suffix = ".exe" if target.startswith("win32-") else ""
    return tuple(name + suffix for name in HELPERS)


def has_macos_signing_env(env: dict[str, str]) -> bool:
    return all(
        env.get(key, "").strip()
        for key in (
            "APPLE_DEVELOPER_CERTIFICATE_P12",
            "APPLE_DEVELOPER_CERTIFICATE_PASSWORD",
            "APPLE_SIGNING_IDENTITY",
        )
    )


def has_macos_notary_api_key_env(env: dict[str, str]) -> bool:
    return all(
        env.get(key, "").strip()
        for key in (
            "APPLE_NOTARY_API_KEY_P8",
            "APPLE_NOTARY_KEY_ID",
            "APPLE_NOTARY_ISSUER_ID",
        )
    )


def has_macos_notary_apple_id_env(env: dict[str, str]) -> bool:
    return all(
        env.get(key, "").strip()
        for key in (
            "APPLE_ID",
            "APPLE_TEAM_ID",
            "APPLE_APP_SPECIFIC_PASSWORD",
        )
    )


def has_windows_signing_env(env: dict[str, str]) -> bool:
    return all(
        env.get(key, "").strip()
        for key in (
            "WINDOWS_SIGNING_CERT_PFX",
            "WINDOWS_SIGNING_CERT_PASSWORD",
        )
    )


def _decode_base64_secret(value: str, label: str) -> bytes:
    try:
        return base64.b64decode(value.strip(), validate=True)
    except Exception as error:
        raise ValueError(f"{label} must be valid base64 data") from error


def _write_secret_file(path: Path, data: bytes) -> None:
    path.write_bytes(data)
    if os.name != "nt":
        os.chmod(path, 0o600)


def _run(command: list[str], *, capture_output: bool = False, runner=subprocess.run) -> subprocess.CompletedProcess:
    result = runner(
        command,
        check=False,
        text=True,
        capture_output=capture_output,
    )
    if result.returncode != 0:
        detail = ""
        if capture_output:
            detail = (result.stderr or result.stdout or "").strip()
        # Never echo full command arguments because certificates/passwords may be present.
        message = f"{command[0]} exited with code {result.returncode}"
        if detail:
            message = f"{message}: {detail}"
        raise RuntimeError(message)
    return result


def find_signtool(target: str) -> str:
    on_path = shutil.which("signtool.exe") or shutil.which("signtool")
    if on_path:
        return on_path
    kits_root = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Windows Kits" / "10" / "bin"
    arch_order = ("arm64", "x64") if target == "win32-arm64" else ("x64", "arm64")
    if kits_root.is_dir():
        versions = sorted(kits_root.iterdir(), reverse=True)
        for version_dir in versions:
            for arch in arch_order:
                candidate = version_dir / arch / "signtool.exe"
                if candidate.is_file():
                    return str(candidate)
    raise RuntimeError("signtool.exe was not found in PATH or Windows Kits 10.")


def _read_macos_keychains(runner=subprocess.run) -> list[str]:
    result = _run(["security", "list-keychains", "-d", "user"], capture_output=True, runner=runner)
    keychains = []
    for line in result.stdout.splitlines():
        entry = line.strip().strip('"')
        if entry:
            keychains.append(entry)
    return keychains


def sign_macos_helpers(
    binaries: list[Path],
    target: str,
    env: dict[str, str],
    *,
    require_signing: bool = False,
    require_notarization: bool = False,
    runner=subprocess.run,
) -> bool:
    if not has_macos_signing_env(env):
        missing = [
            key
            for key in (
                "APPLE_DEVELOPER_CERTIFICATE_P12",
                "APPLE_DEVELOPER_CERTIFICATE_PASSWORD",
                "APPLE_SIGNING_IDENTITY",
            )
            if not env.get(key, "").strip()
        ]
        message = f"Skipping macOS code signing for {target}: missing {', '.join(missing)}."
        if require_signing:
            raise RuntimeError(message)
        print(f"::notice::{message}")
        return False

    p12_bytes = _decode_base64_secret(env["APPLE_DEVELOPER_CERTIFICATE_P12"], "APPLE_DEVELOPER_CERTIFICATE_P12")
    p12_password = env["APPLE_DEVELOPER_CERTIFICATE_PASSWORD"]
    identity = env["APPLE_SIGNING_IDENTITY"].strip()

    with tempfile.TemporaryDirectory(prefix="ferroui-macos-sign-") as tmp:
        tmp_dir = Path(tmp)
        cert_path = tmp_dir / "developer.p12"
        _write_secret_file(cert_path, p12_bytes)
        keychain_path = tmp_dir / "ferroui-signing.keychain-db"
        keychain_password = secrets.token_hex(24)
        previous_keychains = _read_macos_keychains(runner=runner)

        created_keychain = False
        try:
            _run(["security", "create-keychain", "-p", keychain_password, str(keychain_path)], runner=runner)
            created_keychain = True
            _run(["security", "set-keychain-settings", str(keychain_path)], runner=runner)
            _run(["security", "unlock-keychain", "-p", keychain_password, str(keychain_path)], runner=runner)
            _run(
                [
                    "security",
                    "import",
                    str(cert_path),
                    "-P",
                    p12_password,
                    "-A",
                    "-t",
                    "cert",
                    "-f",
                    "pkcs12",
                    "-k",
                    str(keychain_path),
                    "-T",
                    "/usr/bin/codesign",
                    "-T",
                    "/usr/bin/security",
                ],
                runner=runner,
            )
            _run(
                [
                    "security",
                    "set-key-partition-list",
                    "-S",
                    "apple-tool:,apple:,codesign:",
                    "-s",
                    "-k",
                    keychain_password,
                    str(keychain_path),
                ],
                runner=runner,
            )
            search_list = [str(keychain_path), *[kc for kc in previous_keychains if kc != str(keychain_path)]]
            _run(["security", "list-keychains", "-d", "user", "-s", *search_list], runner=runner)

            for binary in binaries:
                _run(
                    [
                        "codesign",
                        "--force",
                        "--options",
                        "runtime",
                        "--timestamp",
                        "--keychain",
                        str(keychain_path),
                        "--sign",
                        identity,
                        str(binary),
                    ],
                    runner=runner,
                )
                _run(["codesign", "--verify", "--strict", "--verbose=2", str(binary)], runner=runner)

            notarize_macos_helpers(
                binaries,
                tmp_dir,
                env,
                require_notarization=require_notarization,
                runner=runner,
            )
        finally:
            if previous_keychains:
                try:
                    _run(["security", "list-keychains", "-d", "user", "-s", *previous_keychains], runner=runner)
                except RuntimeError:
                    pass
            if created_keychain:
                try:
                    _run(["security", "delete-keychain", str(keychain_path)], runner=runner)
                except RuntimeError:
                    pass
    return True


def notarize_macos_helpers(
    binaries: list[Path],
    tmp_dir: Path,
    env: dict[str, str],
    *,
    require_notarization: bool = False,
    runner=subprocess.run,
) -> bool:
    use_api_key = has_macos_notary_api_key_env(env)
    use_apple_id = has_macos_notary_apple_id_env(env)
    if not use_api_key and not use_apple_id:
        message = (
            "macOS helpers signed with Developer ID; skipping notarization "
            "(configure APPLE_NOTARY_API_KEY_P8/KEY_ID/ISSUER_ID or APPLE_ID/APPLE_TEAM_ID/APPLE_APP_SPECIFIC_PASSWORD)."
        )
        if require_notarization:
            raise RuntimeError(message)
        print(f"::notice::{message}")
        return False

    staging = tmp_dir / "notary-payload"
    staging.mkdir(parents=True, exist_ok=True)
    for binary in binaries:
        shutil.copy2(binary, staging / binary.name)
    archive = tmp_dir / "ferroui-vsix-helpers.zip"
    _run(["ditto", "-c", "-k", str(staging), str(archive)], runner=runner)

    command = ["xcrun", "notarytool", "submit", str(archive), "--wait", "--output-format", "json"]
    if use_api_key:
        key_path = tmp_dir / "notary-api-key.p8"
        _write_secret_file(
            key_path,
            _decode_base64_secret(env["APPLE_NOTARY_API_KEY_P8"], "APPLE_NOTARY_API_KEY_P8"),
        )
        command.extend(
            [
                "--key",
                str(key_path),
                "--key-id",
                env["APPLE_NOTARY_KEY_ID"].strip(),
                "--issuer",
                env["APPLE_NOTARY_ISSUER_ID"].strip(),
            ]
        )
    else:
        command.extend(
            [
                "--apple-id",
                env["APPLE_ID"].strip(),
                "--team-id",
                env["APPLE_TEAM_ID"].strip(),
                "--password",
                env["APPLE_APP_SPECIFIC_PASSWORD"],
            ]
        )

    result = _run(command, capture_output=True, runner=runner)
    try:
        payload = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise RuntimeError(f"notarytool returned non-JSON output: {result.stdout.strip()}") from error
    if payload.get("status") != "Accepted":
        raise RuntimeError(f"macOS notarization failed with status: {payload.get('status')!r}")
    print(f"Notarized macOS helpers (submission id: {payload.get('id', 'unknown')}).")
    return True


def sign_windows_helpers(
    binaries: list[Path],
    target: str,
    env: dict[str, str],
    *,
    require_signing: bool = False,
    runner=subprocess.run,
    signtool_finder=find_signtool,
) -> bool:
    if not has_windows_signing_env(env):
        missing = [
            key
            for key in ("WINDOWS_SIGNING_CERT_PFX", "WINDOWS_SIGNING_CERT_PASSWORD")
            if not env.get(key, "").strip()
        ]
        message = f"Skipping Windows Authenticode signing for {target}: missing {', '.join(missing)}."
        if require_signing:
            raise RuntimeError(message)
        print(f"::notice::{message}")
        return False

    pfx_bytes = _decode_base64_secret(env["WINDOWS_SIGNING_CERT_PFX"], "WINDOWS_SIGNING_CERT_PFX")
    pfx_password = env["WINDOWS_SIGNING_CERT_PASSWORD"]
    timestamp_url = env.get("WINDOWS_TIMESTAMP_URL", "").strip() or DEFAULT_TIMESTAMP_URL
    signtool = signtool_finder(target)

    with tempfile.TemporaryDirectory(prefix="ferroui-win-sign-") as tmp:
        pfx_path = Path(tmp) / "authenticode.pfx"
        _write_secret_file(pfx_path, pfx_bytes)
        for binary in binaries:
            _run(
                [
                    signtool,
                    "sign",
                    "/f",
                    str(pfx_path),
                    "/p",
                    pfx_password,
                    "/fd",
                    "SHA256",
                    "/tr",
                    timestamp_url,
                    "/td",
                    "SHA256",
                    str(binary),
                ],
                runner=runner,
            )
            _run([signtool, "verify", "/pa", "/v", str(binary)], runner=runner)
    return True


def sign_directory(
    bin_dir: Path,
    target: str,
    env: dict[str, str] | None = None,
    *,
    require_signing: bool = False,
    require_notarization: bool = False,
    runner=subprocess.run,
    signtool_finder=find_signtool,
) -> bool:
    active_env = dict(os.environ if env is None else env)
    binaries = [bin_dir / name for name in helper_names(target)]
    for binary in binaries:
        if not binary.is_file():
            raise FileNotFoundError(f"Expected native helper at {binary}")

    if target.startswith("darwin-"):
        return sign_macos_helpers(
            binaries,
            target,
            active_env,
            require_signing=require_signing,
            require_notarization=require_notarization,
            runner=runner,
        )
    if target.startswith("win32-"):
        return sign_windows_helpers(
            binaries,
            target,
            active_env,
            require_signing=require_signing,
            runner=runner,
            signtool_finder=signtool_finder,
        )
    print(f"No OS code signing required for Linux target {target}.")
    return False


def verify_vsix_signatures(
    vsix_path: Path,
    target: str,
    env: dict[str, str] | None = None,
    *,
    require_signing: bool = False,
    runner=subprocess.run,
    signtool_finder=find_signtool,
) -> bool:
    active_env = dict(os.environ if env is None else env)
    expected = [f"extension/bin/{name}" for name in helper_names(target)]
    with tempfile.TemporaryDirectory(prefix="ferroui-vsix-verify-") as tmp:
        tmp_dir = Path(tmp)
        extracted: list[Path] = []
        with ZipFile(vsix_path) as archive:
            names = set(archive.namelist())
            for member in expected:
                if member not in names:
                    raise ValueError(f"{vsix_path.name} is missing bundled helper {member}")
                destination = tmp_dir / Path(member).name
                destination.write_bytes(archive.read(member))
                extracted.append(destination)

        if target.startswith("darwin-"):
            if not require_signing and not has_macos_signing_env(active_env):
                print(
                    f"::notice::Skipping macOS VSIX signature verification for {target}: "
                    "signing credentials not configured."
                )
                return False
            for binary in extracted:
                _run(["codesign", "--verify", "--strict", "--verbose=2", str(binary)], runner=runner)
            return True

        if target.startswith("win32-"):
            if not require_signing and not has_windows_signing_env(active_env):
                print(
                    f"::notice::Skipping Windows VSIX signature verification for {target}: "
                    "signing credentials not configured."
                )
                return False
            signtool = signtool_finder(target)
            for binary in extracted:
                _run([signtool, "verify", "/pa", "/v", str(binary)], runner=runner)
            return True

        print(f"Verified bundled Linux helpers exist inside {vsix_path.name} for {target}.")
        return False


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)

    sign_parser = subparsers.add_parser("sign", help="Sign and optionally notarize native helpers in a Cargo bin directory")
    sign_parser.add_argument("bin_dir", type=Path)
    sign_parser.add_argument("--target", required=True, choices=SUPPORTED_TARGETS)
    sign_parser.add_argument("--require-signing", action="store_true")
    sign_parser.add_argument("--require-notarization", action="store_true")

    verify_parser = subparsers.add_parser("verify-vsix", help="Verify helper signatures inside a packaged VSIX")
    verify_parser.add_argument("vsix", type=Path)
    verify_parser.add_argument("--target", required=True, choices=SUPPORTED_TARGETS)
    verify_parser.add_argument("--require-signing", action="store_true")

    args = parser.parse_args()
    try:
        if args.command == "sign":
            sign_directory(
                args.bin_dir,
                args.target,
                require_signing=args.require_signing,
                require_notarization=args.require_notarization,
            )
        else:
            verify_vsix_signatures(
                args.vsix,
                args.target,
                require_signing=args.require_signing,
            )
    except (OSError, ValueError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
