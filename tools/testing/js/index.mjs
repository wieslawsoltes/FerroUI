import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { createInterface } from "node:readline";

export * from "./playwright.mjs";
export * from "./puppeteer.mjs";
export * from "./webdriverio.mjs";
export * from "./browser.mjs";

/**
 * Resolves the `ferroui-auto` binary path from `explicitBin`, `FERROUI_AUTO_BIN`,
 * local workspace Cargo build output, or `PATH`.
 */
export function resolveFerroAutoBin(explicitBin) {
  if (explicitBin) return explicitBin;
  if (process.env.FERROUI_AUTO_BIN) return process.env.FERROUI_AUTO_BIN;
  const ext = process.platform === "win32" ? ".exe" : "";
  const candidates = [
    resolve(process.cwd(), `target/debug/ferroui-auto${ext}`),
    resolve(process.cwd(), `target/release/ferroui-auto${ext}`),
    resolve(process.cwd(), `../../target/debug/ferroui-auto${ext}`),
    resolve(process.cwd(), `../../../target/debug/ferroui-auto${ext}`),
  ];
  for (const candidate of candidates) {
    if (existsSync(candidate)) return candidate;
  }
  return `ferroui-auto${ext}`;
}

function spawnAndWaitForLines(bin, args, options, matchers) {
  const timeoutMs = options.timeoutMs ?? 30_000;
  const env = { ...process.env, ...(options.env ?? {}) };
  const child = spawn(bin, args, {
    cwd: options.cwd,
    env,
    stdio: ["ignore", "pipe", "pipe"],
  });

  const stderrChunks = [];
  const stdoutLines = [];
  const found = {};

  return new Promise((resolvePromise, rejectPromise) => {
    let settled = false;
    const finish = (err) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      if (err) {
        try {
          child.kill("SIGTERM");
        } catch {
          // ignore
        }
        rejectPromise(err);
      } else {
        resolvePromise({
          ...found,
          process: child,
          close: () => stopProcess(child),
        });
      }
    };

    const timer = setTimeout(() => {
      finish(
        new Error(
          `Timed out after ${timeoutMs}ms waiting for ${bin} ${args.join(" ")}.\nstdout:\n${stdoutLines.join("\n")}\nstderr:\n${stderrChunks.join("")}`
        )
      );
    }, timeoutMs);

    child.stderr.on("data", (chunk) => {
      stderrChunks.push(chunk.toString("utf8"));
    });

    const rl = createInterface({ input: child.stdout });
    rl.on("line", (line) => {
      stdoutLines.push(line);
      for (const [key, prefix] of Object.entries(matchers)) {
        if (!found[key] && line.startsWith(prefix)) {
          found[key] = line.slice(prefix.length).trim();
        }
      }
      if (Object.keys(matchers).every((k) => Boolean(found[k]))) {
        finish(null);
      }
    });

    child.on("error", (err) => finish(err));
    child.on("exit", (code, signal) => {
      if (!settled) {
        finish(
          new Error(
            `${bin} exited early (code=${code}, signal=${signal}).\nstdout:\n${stdoutLines.join("\n")}\nstderr:\n${stderrChunks.join("")}`
          )
        );
      }
    });
  });
}

async function stopProcess(child) {
  if (!child || child.exitCode !== null || child.killed) return;
  await new Promise((resolveStop) => {
    const forceTimer = setTimeout(() => {
      try {
        child.kill("SIGKILL");
      } catch {
        // ignore
      }
      resolveStop();
    }, 5_000);
    child.once("exit", () => {
      clearTimeout(forceTimer);
      resolveStop();
    });
    try {
      child.kill("SIGTERM");
    } catch {
      clearTimeout(forceTimer);
      resolveStop();
    }
  });
}

/**
 * Starts the FerroUI Semantic CDP Projection Bridge (`ferroui-auto bridge`).
 *
 * Accepts either `{ app }` (auto-launches the app with `FERROUI_CDP_PORT=0`)
 * or `{ upstream }` (attaches to an already-running FerroUI CDP endpoint).
 */
export async function startBridge(options = {}) {
  const bin = resolveFerroAutoBin(options.ferrouiAutoBin);
  const args = ["bridge", "--port", String(options.port ?? 0)];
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
  return spawnAndWaitForLines(bin, args, options, {
    httpUrl: "FERROUI_CDP_BRIDGE_URL=",
    wsUrl: "FERROUI_CDP_BRIDGE_WS=",
  });
}

/**
 * Starts the FerroUI W3C WebDriver Classic + BiDi + Appium server (`ferroui-auto serve`).
 */
export async function startWebDriver(options = {}) {
  const bin = resolveFerroAutoBin(options.ferrouiAutoBin);
  const args = ["serve", "--port", String(options.port ?? 0)];
  if (options.app) {
    args.push("--app", options.app);
    if (options.headless) {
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
