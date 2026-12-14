import { FerroExports } from "./ferroui.js";
import { loadModule } from "./ferroui-loader.js";

if (typeof window === "undefined") {
    throw new Error("Expected to be running in a browser");
}

const loaded = await loadModule({
    script: "./gauntlet-benchmark-browser.js",
    element: document.getElementById("out"),
});

if (loaded) {
    const runtime = await loaded.createRuntime();
    performance.mark("module instantiated");
    FerroExports.attach(runtime);
    globalThis.gauntletBenchmark = runtime;
    globalThis.gauntletPanics = () => FerroExports.renderThreadPanics;
    performance.mark("runMain start");
    runtime.runMain(globalThis.location.href);
    performance.mark("runMain end");
}
