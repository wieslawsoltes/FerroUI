import { BrowserWindowManager, FerroExports } from "./ferroui.js";
import { loadModule } from "./ferroui-loader.js";

const isBrowser = typeof window !== "undefined";
if (!isBrowser) throw new Error("Expected to be running in a browser");

const loaded = await loadModule({ script: "./browser_windows.js", element: document.getElementById("out") });

if (loaded) {
    const runtime = await loaded.createRuntime();
    FerroExports.attach(runtime);
    globalThis.browserWindows = runtime;
    globalThis.ferrouiWindowManager = BrowserWindowManager;
    runtime.runMain(globalThis.location.search);
}
