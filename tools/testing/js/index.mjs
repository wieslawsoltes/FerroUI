import { spawn, spawnSync } from "node:child_process";
import { statSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { createInterface } from "node:readline";

export * from "./playwright.mjs";
export * from "./puppeteer.mjs";
export * from "./webdriverio.mjs";
export * from "./browser.mjs";

const MAX_LOG_LINES = 200;
const MAX_STDERR_CHARS = 32 * 1024;
const liveChildren = new Set();
let exitHookRegistered = false;

function isExistingFile(filePath) {
  try {
    return statSync(filePath).isFile();
  } catch {
    return false;
  }
}

function killProcessTree(child, signal = "SIGTERM") {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  if (process.platform === "win32") {
    if (child.pid) {
      try {
        const args =
          signal === "SIGKILL"
            ? ["/PID", String(child.pid), "/T", "/F"]
            : ["/PID", String(child.pid), "/T"];
        const res = spawnSync("taskkill", args, {
          stdio: "ignore",
        });
        if (res.status === 0) return;
      } catch {
        // fall through to child.kill
      }
    }
    try {
      child.kill(signal === "SIGKILL" ? "SIGKILL" : undefined);
    } catch {
      // ignore
    }
    return;
  }
  if (child.pid) {
    try {
      process.kill(-child.pid, signal);
      return;
    } catch {
      // fall through to direct child signal
    }
  }
  try {
    child.kill(signal);
  } catch {
    // ignore
  }
}

function cleanupAllLiveChildren(signal = "SIGKILL") {
  for (const child of Array.from(liveChildren)) {
    killProcessTree(child, signal);
  }
  liveChildren.clear();
}

function registerExitCleanup() {
  if (exitHookRegistered) return;
  exitHookRegistered = true;
  process.once("exit", () => {
    cleanupAllLiveChildren("SIGKILL");
  });
  for (const sig of ["SIGINT", "SIGTERM"]) {
    const onSignal = () => {
      cleanupAllLiveChildren("SIGTERM");
      cleanupAllLiveChildren("SIGKILL");
      if (process.listenerCount(sig) <= 1) {
        process.off(sig, onSignal);
        try {
          process.kill(process.pid, sig);
        } catch {
          process.exit(sig === "SIGINT" ? 130 : 143);
        }
      }
    };
    process.on(sig, onSignal);
  }
}

function resolveCargoBinary(name, explicitBin, options = {}) {
  if (explicitBin) return explicitBin;
  const ext = process.platform === "win32" ? ".exe" : "";
  const fileName = name.endsWith(ext) ? name : `${name}${ext}`;
  const candidates = [];

  if (process.env.CARGO_TARGET_DIR) {
    candidates.push(resolve(process.env.CARGO_TARGET_DIR, "debug", fileName));
    candidates.push(resolve(process.env.CARGO_TARGET_DIR, "release", fileName));
  }

  const roots = [];
  if (options.cwd) roots.push(resolve(options.cwd));
  roots.push(process.cwd());

  const seenDirs = new Set();
  for (const start of roots) {
    let dir = start;
    for (let depth = 0; depth <= 6; depth += 1) {
      if (!seenDirs.has(dir)) {
        seenDirs.add(dir);
        candidates.push(resolve(dir, "target", "debug", fileName));
        candidates.push(resolve(dir, "target", "release", fileName));
      }
      const parent = dirname(dir);
      if (parent === dir) break;
      dir = parent;
    }
  }

  for (const candidate of candidates) {
    if (isExistingFile(candidate)) return candidate;
  }
  return fileName;
}

/**
 * Resolves the `ferroui-auto` binary path from `explicitBin`, `FERROUI_AUTO_BIN`,
 * `CARGO_TARGET_DIR`, ancestor Cargo `target/{debug,release}` directories, or `PATH`.
 */
export function resolveFerroAutoBin(explicitBin, options = {}) {
  if (explicitBin) return explicitBin;
  if (process.env.FERROUI_AUTO_BIN) return process.env.FERROUI_AUTO_BIN;
  return resolveCargoBinary("ferroui-auto", undefined, options);
}

/**
 * Resolves a Cargo-built FerroUI application binary (adding `.exe` on Windows) from
 * `explicitBin`, `CARGO_TARGET_DIR`, ancestor `target/{debug,release}` directories, or `PATH`.
 */
export function resolveAppBin(appName, explicitBin, options = {}) {
  return resolveCargoBinary(appName, explicitBin, options);
}

/**
 * Polls an HTTP endpoint until it returns a 2xx status or `timeoutMs` elapses.
 */
export async function waitForReady(url, options = {}) {
  const timeoutMs = options.timeoutMs ?? 15_000;
  const intervalMs = options.intervalMs ?? 100;
  const deadline = Date.now() + timeoutMs;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(url, { signal: AbortSignal.timeout(Math.min(2_000, timeoutMs)) });
      if (res.ok) return res;
      lastError = new Error(`HTTP ${res.status} from ${url}`);
    } catch (err) {
      lastError = err;
    }
    await new Promise((r) => setTimeout(r, intervalMs));
  }
  throw new Error(`Timed out after ${timeoutMs}ms waiting for ${url}: ${lastError?.message ?? lastError}`);
}

function isTruthyEnvFlag(val) {
  if (val === undefined || val === null) return false;
  return ["1", "true", "yes", "on"].includes(String(val).trim().toLowerCase());
}

function spawnAndWaitForLines(bin, args, options, matchers, optionalMatchers = {}) {
  const timeoutMs = options.timeoutMs ?? 30_000;
  const env = { ...process.env, ...(options.env ?? {}) };
  const child = spawn(bin, args, {
    cwd: options.cwd,
    env,
    detached: process.platform !== "win32",
    stdio: [options.keepStdinOpen ? "pipe" : "ignore", "pipe", "pipe"],
  });
  registerExitCleanup();
  liveChildren.add(child);
  child.once("close", () => liveChildren.delete(child));

  const stdoutLines = [];
  let stderrTail = "";
  const found = {};
  const requiredKeys = Object.keys(matchers);
  const allMatchers = { ...optionalMatchers, ...matchers };

  return new Promise((resolvePromise, rejectPromise) => {
    let settled = false;
    const rl = createInterface({ input: child.stdout });
    const finish = (err) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      if (err) {
        rl.close();
        killProcessTree(child, "SIGTERM");
        const escalate = setTimeout(() => {
          killProcessTree(child, "SIGKILL");
        }, 1_500);
        if (typeof escalate.unref === "function") {
          escalate.unref();
        }
        child.once("close", () => clearTimeout(escalate));
        rejectPromise(err);
      } else {
        // Keep draining stdout/stderr without unbounded memory growth after startup.
        resolvePromise({
          ...found,
          process: child,
          close: () => {
            rl.close();
            return stopProcess(child);
          },
        });
      }
    };

    const timer = setTimeout(() => {
      finish(
        new Error(
          `Timed out after ${timeoutMs}ms waiting for ${bin} ${args.join(" ")}.\nstdout:\n${stdoutLines.join("\n")}\nstderr:\n${stderrTail}`
        )
      );
    }, timeoutMs);

    child.stderr.on("data", (chunk) => {
      if (settled) return;
      stderrTail += chunk.toString("utf8");
      if (stderrTail.length > MAX_STDERR_CHARS) {
        stderrTail = stderrTail.slice(-MAX_STDERR_CHARS);
      }
    });

    rl.on("line", (line) => {
      if (!settled) {
        stdoutLines.push(line);
        if (stdoutLines.length > MAX_LOG_LINES) {
          stdoutLines.shift();
        }
        for (const [key, prefix] of Object.entries(allMatchers)) {
          if (!found[key] && line.startsWith(prefix)) {
            found[key] = line.slice(prefix.length).trim();
          }
        }
        if (requiredKeys.length > 0 && requiredKeys.every((k) => Boolean(found[k]))) {
          finish(null);
        }
      }
    });

    if (requiredKeys.length === 0) {
      child.once("spawn", () => finish(null));
    }

    child.on("error", (err) => finish(err));
    child.on("close", (code, signal) => {
      rl.close();
      if (!settled) {
        finish(
          new Error(
            `${bin} exited early (code=${code}, signal=${signal}).\nstdout:\n${stdoutLines.join("\n")}\nstderr:\n${stderrTail}`
          )
        );
      }
    });
  });
}

async function stopProcess(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) {
    liveChildren.delete(child);
    return;
  }
  await new Promise((resolveStop) => {
    let done = false;
    let termTimer = null;
    const finish = () => {
      if (done) return;
      done = true;
      clearTimeout(forceTimer);
      if (termTimer) clearTimeout(termTimer);
      liveChildren.delete(child);
      resolveStop();
    };
    const isWin = process.platform === "win32";
    const forceMs = isWin ? 45_000 : 10_000;
    const termMs = isWin ? 40_000 : 8_000;
    const forceTimer = setTimeout(() => {
      killProcessTree(child, "SIGKILL");
      finish();
    }, forceMs);
    child.once("close", finish);
    if (child.stdin && !child.stdin.destroyed) {
      try {
        child.stdin.end();
      } catch {
        // ignore
      }
      termTimer = setTimeout(() => {
        if (!done) killProcessTree(child, "SIGTERM");
      }, termMs);
    } else {
      killProcessTree(child, "SIGTERM");
    }
  });
}

/**
 * Launches a FerroUI application directly with `FERROUI_CDP_PORT=0` (and optionally
 * `FERROUI_AUTOMATION_PORT=0`), returning its discovered endpoint URL(s) and `close()`.
 */
export async function launchApp(appPath, options = {}) {
  const args = [];
  if (options.headless !== false) {
    args.push("--headless");
  }
  for (const arg of options.appArgs ?? []) {
    args.push(arg);
  }
  const enableCdp = options.cdp !== false;
  const enableAutomation = Boolean(options.automation);
  const env = { ...(options.env ?? {}) };
  const matchers = {};
  const optionalMatchers = {};
  if (enableCdp) {
    env.FERROUI_CDP_PORT = String(options.cdpPort ?? 0);
    matchers.cdpUrl = "FERROUI_CDP_URL=";
  }
  if (enableAutomation) {
    env.FERROUI_AUTOMATION_PORT = String(options.automationPort ?? 0);
    matchers.automationAddr = "FERROUI_AUTOMATION_ADDR=";
    const effectiveNoAuth = Object.prototype.hasOwnProperty.call(
      env,
      "FERROUI_AUTOMATION_NO_AUTH"
    )
      ? env.FERROUI_AUTOMATION_NO_AUTH
      : process.env.FERROUI_AUTOMATION_NO_AUTH;
    if (isTruthyEnvFlag(effectiveNoAuth)) {
      optionalMatchers.automationToken = "FERROUI_AUTOMATION_TOKEN=";
    } else {
      matchers.automationToken = "FERROUI_AUTOMATION_TOKEN=";
    }
  }
  return spawnAndWaitForLines(appPath, args, { ...options, env }, matchers, optionalMatchers);
}

/**
 * Starts the FerroUI Semantic CDP Projection Bridge (`ferroui-auto bridge`).
 *
 * Accepts either `{ app }` (auto-launches the app with `FERROUI_CDP_PORT=0`)
 * or `{ upstream }` (attaches to an already-running FerroUI CDP endpoint).
 */
export async function startBridge(options = {}) {
  const bin = resolveFerroAutoBin(options.ferrouiAutoBin, options);
  const args = ["bridge", "--port", String(options.port ?? 0), "--shutdown-on-stdin-eof"];
  if (options.upstream) {
    args.push("--upstream", options.upstream);
  } else if (options.app) {
    args.push("--launch", options.app);
    if (options.headless !== false) {
      args.push("--headless");
    }
    for (const arg of options.appArgs ?? []) {
      args.push("--arg", arg);
    }
  } else {
    throw new Error("startBridge requires either `options.app` or `options.upstream`");
  }
  if (options.chromeBin) {
    args.push("--chrome", options.chromeBin);
  }
  if (options.syncIntervalMs !== undefined) {
    args.push("--sync-ms", String(options.syncIntervalMs));
  }
  return spawnAndWaitForLines(bin, args, { ...options, keepStdinOpen: true }, {
    httpUrl: "FERROUI_CDP_BRIDGE_URL=",
    wsUrl: "FERROUI_CDP_BRIDGE_WS=",
  });
}

/**
 * Starts the FerroUI W3C WebDriver Classic + BiDi + Appium server (`ferroui-auto serve`).
 */
export async function startWebDriver(options = {}) {
  const bin = resolveFerroAutoBin(options.ferrouiAutoBin, options);
  const args = ["serve", "--port", String(options.port ?? 0)];
  if (options.app) {
    args.push("--app", options.app);
    if (options.headless !== false) {
      args.push("--headless");
    }
    for (const arg of options.appArgs ?? []) {
      args.push("--arg", arg);
    }
  } else if (options.connect) {
    args.push("--connect", options.connect);
    if (options.token) {
      args.push("--token", options.token);
    }
  } else if (options.browserSite) {
    args.push("--browser-site", options.browserSite);
  }
  if (options.cdpUrl) {
    args.push("--cdp", options.cdpUrl);
  }
  return spawnAndWaitForLines(bin, args, options, {
    url: "FERROUI_WEBDRIVER_URL=",
    bidiWsUrl: "FERROUI_BIDI_WS=",
  });
}
