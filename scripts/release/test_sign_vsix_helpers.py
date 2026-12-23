#!/usr/bin/env python3
"""Unit tests for scripts/release/sign_vsix_helpers.py."""

import base64
import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

from scripts.release import sign_vsix_helpers as signer


def make_result(returncode: int = 0, stdout: str = "", stderr: str = "") -> subprocess.CompletedProcess:
    return subprocess.CompletedProcess(args=[], returncode=returncode, stdout=stdout, stderr=stderr)


def write_fake_helpers(directory: Path, target: str) -> None:
    for name in signer.helper_names(target):
        (directory / name).write_bytes(b"binary-content")


def write_fake_vsix(vsix_path: Path, target: str, include_helpers: bool = True) -> None:
    with ZipFile(vsix_path, "w") as archive:
        archive.writestr("extension/package.json", '{"name":"ferroui"}')
        if include_helpers:
            for name in signer.helper_names(target):
                archive.writestr(f"extension/bin/{name}", b"binary-content")


class SignVsixHelpersTests(unittest.TestCase):
    def test_skips_gracefully_when_secrets_missing_unless_required(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_fake_helpers(root, "darwin-arm64")
            self.assertFalse(signer.sign_directory(root, "darwin-arm64", env={}))
            with self.assertRaises(RuntimeError):
                signer.sign_directory(root, "darwin-arm64", env={}, require_signing=True)

            win_dir = root / "win"
            win_dir.mkdir()
            write_fake_helpers(win_dir, "win32-x64")
            self.assertFalse(signer.sign_directory(win_dir, "win32-x64", env={}))
            with self.assertRaises(RuntimeError):
                signer.sign_directory(win_dir, "win32-x64", env={}, require_signing=True)

    def test_macos_signs_notarizes_and_cleans_up_keychain(self):
        commands: list[list[str]] = []

        def fake_runner(cmd, **_kwargs):
            commands.append(cmd)
            if cmd[:3] == ["security", "list-keychains", "-d"] and "-s" not in cmd:
                return make_result(stdout='    "/Users/runner/Library/Keychains/login.keychain-db"\n')
            if cmd[:3] == ["xcrun", "notarytool", "submit"]:
                return make_result(stdout=json.dumps({"id": "sub-123", "status": "Accepted"}))
            return make_result()

        env = {
            "APPLE_DEVELOPER_CERTIFICATE_P12": base64.b64encode(b"fake-p12").decode("ascii"),
            "APPLE_DEVELOPER_CERTIFICATE_PASSWORD": "p12-secret",
            "APPLE_SIGNING_IDENTITY": "Developer ID Application: FerroUI",
            "APPLE_NOTARY_API_KEY_P8": base64.b64encode(b"fake-p8").decode("ascii"),
            "APPLE_NOTARY_KEY_ID": "KEYID123",
            "APPLE_NOTARY_ISSUER_ID": "ISSUER-UUID",
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_fake_helpers(root, "darwin-arm64")
            signed = signer.sign_directory(root, "darwin-arm64", env=env, runner=fake_runner)
            self.assertTrue(signed)

        tool_calls = [cmd[:2] for cmd in commands]
        self.assertIn(["security", "create-keychain"], tool_calls)
        self.assertIn(["security", "delete-keychain"], tool_calls)
        codesign_sign = [c for c in commands if c[0] == "codesign" and "--sign" in c]
        codesign_verify = [c for c in commands if c[0] == "codesign" and "--verify" in c]
        notary = [c for c in commands if c[:3] == ["xcrun", "notarytool", "submit"]]
        self.assertEqual(len(codesign_sign), 2)
        self.assertEqual(len(codesign_verify), 2)
        self.assertEqual(len(notary), 1)
        self.assertIn("--key-id", notary[0])

    def test_macos_cleans_up_keychain_even_when_codesign_fails(self):
        commands: list[list[str]] = []

        def failing_runner(cmd, **_kwargs):
            commands.append(cmd)
            if cmd[:3] == ["security", "list-keychains", "-d"] and "-s" not in cmd:
                return make_result(stdout='    "/Users/runner/Library/Keychains/login.keychain-db"\n')
            if cmd[0] == "codesign":
                return make_result(returncode=1, stderr="codesign failure")
            return make_result()

        env = {
            "APPLE_DEVELOPER_CERTIFICATE_P12": base64.b64encode(b"fake-p12").decode("ascii"),
            "APPLE_DEVELOPER_CERTIFICATE_PASSWORD": "p12-secret",
            "APPLE_SIGNING_IDENTITY": "Developer ID Application: FerroUI",
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_fake_helpers(root, "darwin-x64")
            with self.assertRaises(RuntimeError):
                signer.sign_directory(root, "darwin-x64", env=env, runner=failing_runner)

        self.assertIn(["security", "delete-keychain"], [cmd[:2] for cmd in commands])

    def test_windows_signs_and_verifies_authenticode(self):
        commands: list[list[str]] = []

        def fake_runner(cmd, **_kwargs):
            commands.append(cmd)
            return make_result()

        env = {
            "WINDOWS_SIGNING_CERT_PFX": base64.b64encode(b"fake-pfx").decode("ascii"),
            "WINDOWS_SIGNING_CERT_PASSWORD": "pfx-password",
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_fake_helpers(root, "win32-arm64")
            signed = signer.sign_directory(
                root,
                "win32-arm64",
                env=env,
                runner=fake_runner,
                signtool_finder=lambda _t: "signtool.exe",
            )
            self.assertTrue(signed)

        sign_cmds = [c for c in commands if c[:2] == ["signtool.exe", "sign"]]
        verify_cmds = [c for c in commands if c[:2] == ["signtool.exe", "verify"]]
        self.assertEqual(len(sign_cmds), 2)
        self.assertEqual(len(verify_cmds), 2)
        self.assertTrue(all("/fd" in c and "SHA256" in c for c in sign_cmds))

    def test_verify_vsix_checks_bundled_helpers_and_signatures(self):
        commands: list[list[str]] = []

        def fake_runner(cmd, **_kwargs):
            commands.append(cmd)
            return make_result()

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            vsix_ok = root / "ok.vsix"
            write_fake_vsix(vsix_ok, "darwin-arm64", include_helpers=True)
            self.assertFalse(signer.verify_vsix_signatures(vsix_ok, "darwin-arm64", env={}, runner=fake_runner))
            self.assertEqual(commands, [])

            self.assertTrue(
                signer.verify_vsix_signatures(
                    vsix_ok,
                    "darwin-arm64",
                    env={},
                    require_signing=True,
                    runner=fake_runner,
                )
            )
            self.assertEqual(len(commands), 2)
            self.assertTrue(all(c[0] == "codesign" and "--verify" in c for c in commands))

            vsix_missing = root / "missing.vsix"
            write_fake_vsix(vsix_missing, "win32-x64", include_helpers=False)
            with self.assertRaises(ValueError):
                signer.verify_vsix_signatures(vsix_missing, "win32-x64", env={}, runner=fake_runner)


if __name__ == "__main__":
    unittest.main()
