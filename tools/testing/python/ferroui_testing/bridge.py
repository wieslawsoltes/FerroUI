"""Lifecycle manager for FerroUI's Semantic CDP Projection Bridge (`ferroui-auto bridge`)."""

from __future__ import annotations

import os
from pathlib import Path
import queue
import subprocess
import sys
import threading
import time
from typing import Mapping, Sequence


def resolve_ferroui_auto_bin(explicit: str | os.PathLike[str] | None = None) -> str:
    """Resolve the `ferroui-auto` binary from argument, env var, workspace build, or PATH."""
    if explicit:
        return str(explicit)
    env_bin = os.environ.get("FERROUI_AUTO_BIN")
    if env_bin:
        return env_bin
    ext = ".exe" if sys.platform == "win32" else ""
    cwd = Path.cwd()
    for base in (cwd, cwd.parent, cwd.parent.parent, cwd.parent.parent.parent):
        for profile in ("debug", "release"):
            candidate = base / "target" / profile / f"ferroui-auto{ext}"
            if candidate.is_file():
                return str(candidate)
    return f"ferroui-auto{ext}"


def _spawn_and_wait(
    cmd: Sequence[str],
    matchers: Mapping[str, str],
    *,
    cwd: str | os.PathLike[str] | None = None,
    env: Mapping[str, str] | None = None,
    timeout: float = 30.0,
) -> tuple[subprocess.Popen[str], dict[str, str]]:
    merged_env = os.environ.copy()
    if env:
        merged_env.update(env)

    proc = subprocess.Popen(
        list(cmd),
        cwd=str(cwd) if cwd else None,
        env=merged_env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        bufsize=1,
    )

    lines_q: queue.Queue[str | None] = queue.Queue()
    stderr_lines: list[str] = []
    stdout_lines: list[str] = []

    def _read_stdout() -> None:
        assert proc.stdout is not None
        for line in proc.stdout:
            lines_q.put(line.rstrip("\r\n"))
        lines_q.put(None)

    def _read_stderr() -> None:
        assert proc.stderr is not None
        for line in proc.stderr:
            stderr_lines.append(line.rstrip("\r\n"))

    threading.Thread(target=_read_stdout, daemon=True).start()
    threading.Thread(target=_read_stderr, daemon=True).start()

    found: dict[str, str] = {}
    deadline = time.monotonic() + timeout

    while len(found) < len(matchers):
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            _terminate(proc)
            raise TimeoutError(
                f"Timed out after {timeout}s waiting for {' '.join(cmd)}.\n"
                f"stdout:\n{os.linesep.join(stdout_lines)}\n"
                f"stderr:\n{os.linesep.join(stderr_lines)}"
            )
        try:
            line = lines_q.get(timeout=min(0.25, remaining))
        except queue.Empty:
            if proc.poll() is not None:
                raise RuntimeError(
                    f"Process exited early (code={proc.returncode}): {' '.join(cmd)}\n"
                    f"stdout:\n{os.linesep.join(stdout_lines)}\n"
                    f"stderr:\n{os.linesep.join(stderr_lines)}"
                )
            continue
        if line is None:
            _terminate(proc)
            raise RuntimeError(
                f"Process closed stdout before emitting ready markers: {' '.join(cmd)}\n"
                f"stdout:\n{os.linesep.join(stdout_lines)}\n"
                f"stderr:\n{os.linesep.join(stderr_lines)}"
            )
        stdout_lines.append(line)
        for key, prefix in matchers.items():
            if key not in found and line.startswith(prefix):
                found[key] = line[len(prefix) :].strip()

    return proc, found


def _terminate(proc: subprocess.Popen[str] | None) -> None:
    if proc is None or proc.poll() is not None:
        return
    try:
        proc.terminate()
        proc.wait(timeout=5.0)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=2.0)


class FerroBridge:
    """Context manager that runs `ferroui-auto bridge` for Playwright / Puppeteer tests."""

    def __init__(
        self,
        *,
        app: str | os.PathLike[str] | None = None,
        upstream: str | None = None,
        headless: bool = True,
        app_args: Sequence[str] = (),
        port: int = 0,
        chrome_bin: str | os.PathLike[str] | None = None,
        sync_interval_ms: int | None = None,
        ferroui_auto_bin: str | os.PathLike[str] | None = None,
        cwd: str | os.PathLike[str] | None = None,
        env: Mapping[str, str] | None = None,
        timeout: float = 30.0,
    ) -> None:
        if not app and not upstream:
            raise ValueError("FerroBridge requires either `app` or `upstream`")
        self.app = str(app) if app else None
        self.upstream = upstream
        self.headless = headless
        self.app_args = list(app_args)
        self.port = port
        self.chrome_bin = str(chrome_bin) if chrome_bin else None
        self.sync_interval_ms = sync_interval_ms
        self.ferroui_auto_bin = resolve_ferroui_auto_bin(ferroui_auto_bin)
        self.cwd = cwd
        self.env = env
        self.timeout = timeout
        self.process: subprocess.Popen[str] | None = None
        self.http_url: str = ""
        self.ws_url: str = ""

    def start(self) -> "FerroBridge":
        cmd = [self.ferroui_auto_bin, "bridge", "--port", str(self.port)]
        if self.upstream:
            cmd.extend(["--upstream", self.upstream])
        elif self.app:
            cmd.extend(["--launch", self.app])
            if self.headless:
                cmd.append("--headless")
            for arg in self.app_args:
                cmd.extend(["--arg", arg])
        if self.chrome_bin:
            cmd.extend(["--chrome", self.chrome_bin])
        if self.sync_interval_ms is not None:
            cmd.extend(["--sync-ms", str(self.sync_interval_ms)])

        proc, found = _spawn_and_wait(
            cmd,
            {
                "http_url": "FERROUI_CDP_BRIDGE_URL=",
                "ws_url": "FERROUI_CDP_BRIDGE_WS=",
            },
            cwd=self.cwd,
            env=self.env,
            timeout=self.timeout,
        )
        self.process = proc
        self.http_url = found["http_url"]
        self.ws_url = found["ws_url"]
        return self

    def close(self) -> None:
        _terminate(self.process)
        self.process = None

    def __enter__(self) -> "FerroBridge":
        return self.start()

    def __exit__(self, *_: object) -> None:
        self.close()
