"""Lifecycle managers and helpers for FerroUI's Semantic CDP Projection Bridge and apps."""

from __future__ import annotations

import atexit
from collections import deque
from contextlib import contextmanager
import os
from pathlib import Path
import queue
import signal
import subprocess
import sys
import threading
import time
from typing import Any, Iterator, Mapping, Sequence
from urllib.parse import parse_qsl, urlencode, urlsplit, urlunsplit

_LIVE_PROCS_LOCK = threading.Lock()
_LIVE_PROCS: set[subprocess.Popen[str]] = set()
_ATEXIT_REGISTERED = False
_SIGNALS_REGISTERED = False


def _install_signal_handlers() -> None:
    global _SIGNALS_REGISTERED
    if _SIGNALS_REGISTERED or threading.current_thread() is not threading.main_thread():
        return
    _SIGNALS_REGISTERED = True
    for sig_name in ("SIGINT", "SIGTERM"):
        sig = getattr(signal, sig_name, None)
        if sig is None:
            continue
        try:
            prev = signal.getsignal(sig)
        except (ValueError, OSError):
            continue

        def _make_handler(target_sig: int, previous: Any) -> Any:
            def _handler(signum: int, frame: Any) -> None:
                _cleanup_all_live_procs()
                if callable(previous):
                    previous(signum, frame)
                elif previous == signal.SIG_IGN:
                    return
                elif target_sig == signal.SIGINT:
                    raise KeyboardInterrupt()
                else:
                    signal.signal(target_sig, signal.SIG_DFL)
                    os.kill(os.getpid(), target_sig)

            return _handler

        try:
            signal.signal(sig, _make_handler(sig, prev))
        except (ValueError, OSError):
            pass


def _register_live_proc(proc: subprocess.Popen[str]) -> None:
    global _ATEXIT_REGISTERED
    with _LIVE_PROCS_LOCK:
        _LIVE_PROCS.add(proc)
        if not _ATEXIT_REGISTERED:
            atexit.register(_cleanup_all_live_procs)
            _ATEXIT_REGISTERED = True
    _install_signal_handlers()


def _unregister_live_proc(proc: subprocess.Popen[str]) -> None:
    with _LIVE_PROCS_LOCK:
        _LIVE_PROCS.discard(proc)


def _cleanup_all_live_procs() -> None:
    with _LIVE_PROCS_LOCK:
        procs = list(_LIVE_PROCS)
        _LIVE_PROCS.clear()
    for proc in procs:
        _terminate(proc)


def _resolve_cargo_bin(
    name: str,
    explicit: str | os.PathLike[str] | None = None,
    *,
    cwd: str | os.PathLike[str] | None = None,
) -> str:
    if explicit:
        return str(explicit)
    ext = ".exe" if sys.platform == "win32" else ""
    file_name = name if name.endswith(ext) else f"{name}{ext}"
    candidates: list[Path] = []

    target_dir = os.environ.get("CARGO_TARGET_DIR")
    if target_dir:
        base_target = Path(target_dir)
        candidates.append(base_target / "debug" / file_name)
        candidates.append(base_target / "release" / file_name)

    roots: list[Path] = []
    if cwd is not None:
        roots.append(Path(cwd).resolve())
    roots.append(Path.cwd().resolve())

    seen: set[Path] = set()
    for start in roots:
        cur = start
        for _ in range(7):
            if cur not in seen:
                seen.add(cur)
                candidates.append(cur / "target" / "debug" / file_name)
                candidates.append(cur / "target" / "release" / file_name)
            if cur.parent == cur:
                break
            cur = cur.parent

    for candidate in candidates:
        if candidate.is_file():
            return str(candidate)
    return file_name


def resolve_ferroui_auto_bin(
    explicit: str | os.PathLike[str] | None = None,
    *,
    cwd: str | os.PathLike[str] | None = None,
) -> str:
    """Resolve the `ferroui-auto` binary from argument, env var, workspace build, or PATH."""
    if explicit:
        return str(explicit)
    env_bin = os.environ.get("FERROUI_AUTO_BIN")
    if env_bin:
        return env_bin
    return _resolve_cargo_bin("ferroui-auto", None, cwd=cwd)


def resolve_app_bin(
    name: str,
    explicit: str | os.PathLike[str] | None = None,
    *,
    cwd: str | os.PathLike[str] | None = None,
) -> str:
    """Resolve a Cargo-built FerroUI app binary (adding `.exe` on Windows)."""
    return _resolve_cargo_bin(name, explicit, cwd=cwd)


def with_accessibility_query(url: str) -> str:
    """Append `ferroui-a11y=1` to an absolute or relative Browser WASM URL."""
    parts = urlsplit(url)
    pairs = [(k, v) for (k, v) in parse_qsl(parts.query, keep_blank_values=True) if k != "ferroui-a11y"]
    pairs.append(("ferroui-a11y", "1"))
    return urlunsplit((parts.scheme, parts.netloc, parts.path, urlencode(pairs), parts.fragment))


def _signal_process_group(proc: subprocess.Popen[str], sig: int) -> None:
    if sys.platform != "win32":
        try:
            os.killpg(proc.pid, sig)
            return
        except (ProcessLookupError, PermissionError, OSError):
            pass
    try:
        if sig == getattr(signal, "SIGKILL", signal.SIGTERM):
            proc.kill()
        else:
            proc.terminate()
    except OSError:
        pass


def _close_pipes(proc: subprocess.Popen[str]) -> None:
    for pipe in (proc.stdout, proc.stderr, proc.stdin):
        if pipe is not None:
            try:
                pipe.close()
            except OSError:
                pass


def _is_truthy_env(val: str | None) -> bool:
    return bool(val and val.strip().lower() in {"1", "true", "yes", "on"})


def _terminate(proc: subprocess.Popen[str] | None) -> None:
    if proc is None:
        return
    _unregister_live_proc(proc)
    try:
        if proc.poll() is None:
            if proc.stdin is not None:
                try:
                    proc.stdin.close()
                except OSError:
                    pass
                # On Windows, headless Chromium teardown (Job Object termination and
                # profile directory unlock) can take ~25-30s under Defender/kernel I/O;
                # wait long enough for `ferroui-auto`'s Drop cleanup to finish so
                # temporary profile directories are not leaked.
                eof_timeout = 45.0 if sys.platform == "win32" else 10.0
                try:
                    proc.wait(timeout=eof_timeout)
                    return
                except subprocess.TimeoutExpired:
                    pass
            if sys.platform == "win32":
                # Give Rust Drop cleanup a brief chance to remove temp profile dirs before taskkill /F.
                ctrl_break = getattr(signal, "CTRL_BREAK_EVENT", None)
                if ctrl_break is not None:
                    try:
                        proc.send_signal(ctrl_break)
                        proc.wait(timeout=1.5)
                        return
                    except (OSError, ValueError, subprocess.TimeoutExpired):
                        pass
                try:
                    res = subprocess.run(
                        ["taskkill", "/PID", str(proc.pid), "/T", "/F"],
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL,
                        check=False,
                    )
                    if res.returncode == 0:
                        try:
                            proc.wait(timeout=5.0)
                        except subprocess.TimeoutExpired:
                            pass
                        return
                except OSError:
                    pass
            _signal_process_group(proc, signal.SIGTERM)
            try:
                proc.wait(timeout=5.0)
            except subprocess.TimeoutExpired:
                _signal_process_group(proc, getattr(signal, "SIGKILL", signal.SIGTERM))
                try:
                    proc.wait(timeout=2.0)
                except subprocess.TimeoutExpired:
                    pass
    finally:
        _close_pipes(proc)


def _spawn_and_wait(
    cmd: Sequence[str],
    matchers: Mapping[str, str],
    *,
    optional_matchers: Mapping[str, str] | None = None,
    cwd: str | os.PathLike[str] | None = None,
    env: Mapping[str, str] | None = None,
    timeout: float = 30.0,
    keep_stdin_open: bool = False,
) -> tuple[subprocess.Popen[str], dict[str, str]]:
    merged_env = os.environ.copy()
    if env:
        merged_env.update(env)

    popen_kwargs: dict[str, Any] = {
        "cwd": str(cwd) if cwd else None,
        "env": merged_env,
        "stdin": subprocess.PIPE if keep_stdin_open else subprocess.DEVNULL,
        "stdout": subprocess.PIPE,
        "stderr": subprocess.PIPE,
        "text": True,
        "encoding": "utf-8",
        "errors": "replace",
        "bufsize": 1,
    }
    if sys.platform != "win32":
        popen_kwargs["start_new_session"] = True
    else:
        create_group = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0)
        if create_group:
            popen_kwargs["creationflags"] = create_group

    proc = subprocess.Popen(list(cmd), **popen_kwargs)
    _register_live_proc(proc)

    lines_q: queue.Queue[str | None] = queue.Queue()
    ready_event = threading.Event()
    stderr_lines: deque[str] = deque(maxlen=200)
    stdout_lines: deque[str] = deque(maxlen=200)

    def _read_stdout() -> None:
        assert proc.stdout is not None
        try:
            for line in proc.stdout:
                if not ready_event.is_set():
                    lines_q.put(line.rstrip("\r\n"))
        except (OSError, ValueError):
            pass
        finally:
            if not ready_event.is_set():
                lines_q.put(None)

    def _read_stderr() -> None:
        assert proc.stderr is not None
        try:
            for line in proc.stderr:
                if not ready_event.is_set():
                    stderr_lines.append(line.rstrip("\r\n"))
        except (OSError, ValueError):
            pass

    threading.Thread(target=_read_stdout, daemon=True).start()
    stderr_thread = threading.Thread(target=_read_stderr, daemon=True)
    stderr_thread.start()

    found: dict[str, str] = {}
    all_matchers: dict[str, str] = dict(optional_matchers or {})
    all_matchers.update(matchers)
    deadline = time.monotonic() + timeout

    try:
        while any(k not in found for k in matchers):
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                _terminate(proc)
                stderr_thread.join(timeout=0.5)
                raise TimeoutError(
                    f"Timed out after {timeout}s waiting for {' '.join(cmd)}.\n"
                    f"stdout:\n{os.linesep.join(stdout_lines)}\n"
                    f"stderr:\n{os.linesep.join(stderr_lines)}"
                )
            try:
                line = lines_q.get(timeout=min(0.25, remaining))
            except queue.Empty:
                if proc.poll() is not None:
                    stderr_thread.join(timeout=0.5)
                    _terminate(proc)
                    raise RuntimeError(
                        f"Process exited early (code={proc.returncode}): {' '.join(cmd)}\n"
                        f"stdout:\n{os.linesep.join(stdout_lines)}\n"
                        f"stderr:\n{os.linesep.join(stderr_lines)}"
                    )
                continue
            if line is None:
                stderr_thread.join(timeout=0.5)
                _terminate(proc)
                raise RuntimeError(
                    f"Process closed stdout before emitting ready markers: {' '.join(cmd)}\n"
                    f"stdout:\n{os.linesep.join(stdout_lines)}\n"
                    f"stderr:\n{os.linesep.join(stderr_lines)}"
                )
            stdout_lines.append(line)
            for key, prefix in all_matchers.items():
                if key not in found and line.startswith(prefix):
                    found[key] = line[len(prefix) :].strip()
    except BaseException:
        ready_event.set()
        _terminate(proc)
        raise

    ready_event.set()
    return proc, found


class FerroApp:
    """Context manager that launches a FerroUI app directly with CDP / Automation endpoints."""

    def __init__(
        self,
        app: str | os.PathLike[str],
        *,
        headless: bool = True,
        app_args: Sequence[str] = (),
        cdp: bool = True,
        cdp_port: int = 0,
        automation: bool = False,
        automation_port: int = 0,
        cwd: str | os.PathLike[str] | None = None,
        env: Mapping[str, str] | None = None,
        timeout: float = 30.0,
    ) -> None:
        self.app = str(app)
        self.headless = headless
        self.app_args = list(app_args)
        self.cdp = cdp
        self.cdp_port = cdp_port
        self.automation = automation
        self.automation_port = automation_port
        self.cwd = cwd
        self.env = env
        self.timeout = timeout
        self.process: subprocess.Popen[str] | None = None
        self.cdp_url: str = ""
        self.automation_addr: str = ""
        self.automation_token: str = ""

    def start(self) -> "FerroApp":
        if self.process is not None and self.process.poll() is None:
            return self
        cmd = [self.app]
        if self.headless:
            cmd.append("--headless")
        cmd.extend(self.app_args)
        env = dict(self.env or {})
        matchers: dict[str, str] = {}
        optional_matchers: dict[str, str] = {}
        if self.cdp:
            env["FERROUI_CDP_PORT"] = str(self.cdp_port)
            matchers["cdp_url"] = "FERROUI_CDP_URL="
        if self.automation:
            env["FERROUI_AUTOMATION_PORT"] = str(self.automation_port)
            matchers["automation_addr"] = "FERROUI_AUTOMATION_ADDR="
            no_auth = (
                env["FERROUI_AUTOMATION_NO_AUTH"]
                if "FERROUI_AUTOMATION_NO_AUTH" in env
                else os.environ.get("FERROUI_AUTOMATION_NO_AUTH")
            )
            if _is_truthy_env(no_auth):
                optional_matchers["automation_token"] = "FERROUI_AUTOMATION_TOKEN="
            else:
                matchers["automation_token"] = "FERROUI_AUTOMATION_TOKEN="
        proc, found = _spawn_and_wait(
            cmd,
            matchers,
            optional_matchers=optional_matchers,
            cwd=self.cwd,
            env=env,
            timeout=self.timeout,
        )
        self.process = proc
        self.cdp_url = found.get("cdp_url", "")
        self.automation_addr = found.get("automation_addr", "")
        self.automation_token = found.get("automation_token", "")
        return self

    def close(self) -> None:
        _terminate(self.process)
        self.process = None

    def __enter__(self) -> "FerroApp":
        return self.start()

    def __exit__(self, *_: object) -> None:
        self.close()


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
        self.ferroui_auto_bin = resolve_ferroui_auto_bin(ferroui_auto_bin, cwd=cwd)
        self.cwd = cwd
        self.env = env
        self.timeout = timeout
        self.process: subprocess.Popen[str] | None = None
        self.http_url: str = ""
        self.ws_url: str = ""

    @property
    def url(self) -> str:
        """Convenience alias for `http_url`."""
        return self.http_url

    def start(self) -> "FerroBridge":
        if self.process is not None and self.process.poll() is None:
            return self
        cmd = [self.ferroui_auto_bin, "bridge", "--port", str(self.port), "--shutdown-on-stdin-eof"]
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
            keep_stdin_open=True,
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


class PlaywrightFerroSession:
    """Connected Playwright session with `FerroUI.*` CDP helpers."""

    def __init__(self, browser: Any, context: Any, page: Any, cdp: Any, bridge: FerroBridge | None) -> None:
        self.browser = browser
        self.context = context
        self.page = page
        self.cdp = cdp
        self.bridge = bridge

    def invoke_action(self, name: str, args: Mapping[str, Any] | None = None) -> Any:
        res = self.cdp.send("FerroUI.invokeAction", {"name": name, "args": dict(args or {})})
        return res.get("result")

    def get_snapshot(self) -> dict[str, Any]:
        return dict(self.cdp.send("FerroUI.getSnapshot"))

    def visual_audit(self) -> dict[str, Any]:
        return dict(self.cdp.send("FerroUI.visualAudit"))

    def get_frame_stats(self) -> dict[str, Any]:
        return dict(self.cdp.send("FerroUI.getFrameStats"))


@contextmanager
def connect_playwright(
    playwright: Any,
    *,
    endpoint: str | None = None,
    **bridge_kwargs: Any,
) -> Iterator[PlaywrightFerroSession]:
    """Context manager connecting Playwright to a FerroUI app over the Semantic CDP Bridge."""
    bridge: FerroBridge | None = None
    if endpoint is None:
        bridge = FerroBridge(**bridge_kwargs).start()
        endpoint = bridge.http_url
    browser = None
    cdp = None
    try:
        browser = playwright.chromium.connect_over_cdp(endpoint)
        context = browser.contexts[0]
        page = context.pages[0]
        cdp = context.new_cdp_session(page)
        yield PlaywrightFerroSession(browser, context, page, cdp, bridge)
    finally:
        if cdp is not None:
            try:
                cdp.detach()
            except Exception:
                pass
        if browser is not None:
            try:
                browser.close()
            except Exception:
                pass
        if bridge is not None:
            bridge.close()
