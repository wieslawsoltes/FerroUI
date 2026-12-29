import { FerroExports } from "./ferroui.js";
import { loadModule } from "./ferroui-loader.js";

// The module of the scene of #1139 (examples/shadow_scene/main.rs): a site built without threads.
const loaded = await loadModule({ script: "./shadow_scene.js", element: document.getElementById("out") });

if (loaded) {
    const runtime = await loaded.createRuntime();
    FerroExports.attach(runtime);
    // For the test (scripts/browser/tests/shadow_scene.test.mjs) and for inspection from the console.
    globalThis.shadowScene = runtime;
    runtime.runMain(globalThis.location.search);
}
