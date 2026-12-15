// End-to-end multi-window browser tests in headless Chrome over CDP.
//
// Verifies real separate browser popup windows (`window.open("about:blank", ...)`),
// cross-window GPU rendering (ProGPU WebGPU, Skia WebGL2/Software2D, Vello WebGL2),
// pointer & keyboard input inside child popups, resize/move, modal parent blocking,
// popup-blocker overlay fallback + one-click promotion to a real browser popup,
// SPA navigation preserving open child windows, BrowserAppState persistence/restore,
// and SingleView backward compatibility.
//
// Usage:
//   scripts/build-browser.sh browser_windows --no-default-features --features progpu
//   node scripts/browser/tests/browser_windows.test.mjs target/browser-progpu/browser_windows Renderer=ProGPU
//
//   scripts/build-browser.sh browser_windows
//   node scripts/browser/tests/browser_windows.test.mjs target/browser/browser_windows
//   node scripts/browser/tests/browser_windows.test.mjs target/browser/browser_windows RenderingMode=Software2D
//
//   scripts/build-browser.sh browser_windows --no-default-features --features vello
//   node scripts/browser/tests/browser_windows.test.mjs target/browser-vello/browser_windows Renderer=Vello

import path from "node:path";
import { fileURLToPath } from "node:url";
import { open, run, assert, sleep, decodePng, colours } from "../harness.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const site = process.argv[2] ?? path.join(process.env.CARGO_TARGET_DIR ?? path.join(root, "target"), "browser", "browser_windows");
const always = (process.argv[3] ?? "").replace(/^[?&]/, "");
const withParam = (query, param) => !param ? query : (query ? `${query}&${param}` : `?${param}`);

function parseState(raw) {
    return JSON.parse(raw);
}

async function getState(page) {
    return parseState(await page.evaluate("browserWindows.bwState()"));
}

async function findPopupTargets(page) {
    const res = await page.browserSend("Target.getTargets");
    const infos = res?.targetInfos ?? [];
    return infos.filter(t => t.type === "page" && t.url === "about:blank");
}

async function waitForPopupTarget(page, expectedCount = 1, timeout = 15000) {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
        const popups = await findPopupTargets(page);
        if (popups.length >= expectedCount) {
            return popups;
        }
        await sleep(100);
    }
    throw new Error(`timed out waiting for ${expectedCount} popup target(s)\n${page.log.slice(-10).join("\n")}`);
}

async function attachPopup(page, targetId) {
    const attached = await page.send("Target.attachToTarget", { targetId, flatten: true });
    if (attached.error || !attached.sessionId) {
        throw new Error(`failed to attach to popup target ${targetId}: ${JSON.stringify(attached)}`);
    }
    const sid = attached.sessionId;
    await page.send("Runtime.enable", {}, sid);
    await page.send("Page.enable", {}, sid);
    return {
        sessionId: sid,
        async evaluate(expr) {
            const r = await page.send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true }, sid);
            if (r.exceptionDetails) {
                throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
            }
            return r.result?.value;
        },
        async screenshot() {
            const shot = await page.send("Page.captureScreenshot", { format: "png" }, sid);
            if (shot.error || !shot.data) {
                throw new Error(`popup screenshot failed: ${JSON.stringify(shot)}`);
            }
            return decodePng(Buffer.from(shot.data, "base64"));
        },
        async click(x, y) {
            await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, pointerType: "mouse" }, sid);
            await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount: 1, pointerType: "mouse" }, sid);
            await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", buttons: 0, clickCount: 1, pointerType: "mouse" }, sid);
            await sleep(150);
        },
        async type(text) {
            for (const ch of text) {
                const code = /^[a-z]$/i.test(ch) ? `Key${ch.toUpperCase()}` : "";
                const keyCode = ch.toUpperCase().charCodeAt(0);
                await page.send("Input.dispatchKeyEvent", {
                    type: "keyDown", key: ch, code, text: ch, windowsVirtualKeyCode: keyCode, nativeVirtualKeyCode: keyCode
                }, sid);
                await page.send("Input.dispatchKeyEvent", {
                    type: "keyUp", key: ch, code, windowsVirtualKeyCode: keyCode, nativeVirtualKeyCode: keyCode
                }, sid);
                await sleep(50);
            }
        },
        async detach() {
            await page.send("Target.detachFromTarget", { sessionId: sid }).catch(() => {});
        }
    };
}

function hasColorNear(capture, targetRgb, tolerance = 22) {
    let matches = 0;
    for (let y = 4; y < capture.height; y += 6) {
        for (let x = 4; x < capture.width; x += 6) {
            const p = capture.pixel(x, y);
            if (Math.abs(p[0] - targetRgb[0]) <= tolerance &&
                Math.abs(p[1] - targetRgb[1]) <= tolerance &&
                Math.abs(p[2] - targetRgb[2]) <= tolerance) {
                matches++;
            }
        }
    }
    return matches;
}

async function startPage(query = "") {
    const fullQuery = withParam(query, always);
    const page = await open(site, { query: fullQuery, width: 520, height: 420 });
    await page.waitForView(900);
    await page.waitFor("globalThis.browserWindows && JSON.parse(browserWindows.bwState()).frames >= 1", 30000);
    return page;
}

const checks = [];

checks.push(["main window renders and opens a real browser popup window with live pixels, clicks, and typing", async () => {
    const page = await startPage();
    try {
        const init = await getState(page);
        assert(init.lifetime === "desktop", `expected desktop lifetime, got ${init.lifetime}`);
        assert(init.main_host === "main_page", `expected main_page host, got ${init.main_host}`);
        assert(init.frames >= 1, `expected at least 1 rendered frame, got ${init.frames}`);

        // Main window canvas shows cobalt-blue background (#1E3A5F = [30, 58, 95]).
        const mainShot = await page.screenshot();
        assert(hasColorNear(mainShot, [30, 58, 95]) > 20, `main window did not render cobalt background (colours=${colours(mainShot)})`);

        // Click "Open Child Window" button inside main FerroUI canvas (real user gesture!).
        await page.click(100, 74);
        await page.waitFor("JSON.parse(browserWindows.bwState()).children.length === 1", 15000);
        const afterOpen = await getState(page);
        assert(afterOpen.main_clicks >= 1, `main button click did not fire (state=${JSON.stringify(afterOpen)})`);
        assert(afterOpen.children[0].host === "popup", `expected real popup host, got ${afterOpen.children[0].host}`);
        assert(afterOpen.children[0].popup_open === true, `expected popup_open=true`);

        // Inspect the REAL separate browser popup window via CDP Target attachment!
        const popups = await waitForPopupTarget(page, 1);
        const popup = await attachPopup(page, popups[0].targetId);
        try {
            const hasOpener = await popup.evaluate("window.opener !== null && document.querySelector('canvas') !== null");
            assert(hasOpener === true, "child popup must have live window.opener and rendered <canvas>");

            const popupTitle = await popup.evaluate("document.title");
            assert(popupTitle === "Popup From Click", `expected popup title 'Popup From Click', got '${popupTitle}'`);

            // Wait for frames in the popup canvas and capture screenshot of the REAL child browser window!
            await sleep(700);
            const popShot = await popup.screenshot();
            const emeraldMatches = hasColorNear(popShot, [31, 157, 85]);
            assert(emeraldMatches > 20, `child popup did not render emerald background (#1F9D55): matches=${emeraldMatches}, colours=${colours(popShot)}, size=${popShot.width}x${popShot.height}`);
            assert(colours(popShot) >= 3, `child popup rendered flat color only (colours=${colours(popShot)})`);

            // Click "Child Action" button inside the child popup window and verify Rust handler runs!
            await popup.click(90, 72);
            await sleep(250);
            let s = await getState(page);
            assert(s.children[0].clicks >= 1, `child popup button click did not reach FerroUI (clicks=${s.children[0].clicks})`);

            // Focus the TextBox inside the child popup and type real keys!
            await popup.click(100, 125);
            await sleep(150);
            await popup.type("abc");
            await sleep(250);
            s = await getState(page);
            assert(s.children[0].text.includes("abc"), `typing inside child popup did not update TextBox (text='${s.children[0].text}')`);

            // Programmatic move & resize updates child popup cleanly and keeps rendering.
            const moved = await page.evaluate("browserWindows.bwMoveResizeChild(0, 240, 200, 480, 360)");
            assert(moved === true, "bwMoveResizeChild returned false");
            await sleep(450);
            const resizedShot = await popup.screenshot();
            assert(hasColorNear(resizedShot, [31, 157, 85]) > 20, "child popup lost rendered pixels after resize");
        } finally {
            await popup.detach();
        }

        // Close child popup cleanly and verify no console errors.
        await page.evaluate("browserWindows.bwCloseChild(0)");
        await sleep(300);
        const remaining = await findPopupTargets(page);
        assert(remaining.length === 0, `expected 0 popup targets after close, found ${remaining.length}`);
        assert(page.errors.length === 0, `unexpected browser errors:\n${page.errors.join("\n")}`);
    } finally {
        await page.close();
    }
}]);

checks.push(["SPA navigation preserves open child popup window and updates URL hash & history", async () => {
    const page = await startPage("?NavMode=hash");
    try {
        await page.click(100, 74); // open real child popup
        await page.waitFor("JSON.parse(browserWindows.bwState()).children.length === 1", 15000);
        await waitForPopupTarget(page, 1);

        // Push & replace routes in Hash mode.
        assert(await page.evaluate("browserWindows.bwNavigate('push', '/docs/42', '{\"doc\":42}')") === "ok", "push failed");
        assert(await page.evaluate("location.hash") === "#/docs/42", `expected #/docs/42, got ${await page.evaluate("location.hash")}`);

        assert(await page.evaluate("browserWindows.bwNavigate('replace', '/docs/99', '{\"doc\":99}')") === "ok", "replace failed");
        assert(await page.evaluate("location.hash") === "#/docs/99", `expected #/docs/99, got ${await page.evaluate("location.hash")}`);

        // Browser back returns to /home while child popup stays open and alive!
        await page.evaluate("browserWindows.bwNavigate('back', '', '')");
        await page.waitFor("JSON.parse(browserWindows.bwState()).nav_route === '/home'", 10000);
        let st = await getState(page);
        assert(st.children[0].popup_open === true, "child popup must stay open across SPA back navigation");
        assert((await findPopupTargets(page)).length === 1, "popup target must remain alive after SPA back");

        // Forward restores /docs/99 with state!
        await page.evaluate("browserWindows.bwNavigate('forward', '', '')");
        await page.waitFor("JSON.parse(browserWindows.bwState()).nav_route === '/docs/99'", 10000);
        st = await getState(page);
        assert(st.nav_state === '{"doc":99}', `expected restored state '{"doc":99}', got '${st.nav_state}'`);
        assert(st.children[0].popup_open === true, "child popup must stay open across SPA forward navigation");
        assert(page.errors.length === 0, `unexpected browser errors:\n${page.errors.join("\n")}`);
    } finally {
        await page.close();
    }
}]);

checks.push(["modal dialog disables main window and fires got_input_when_disabled", async () => {
    const page = await startPage();
    try {
        await page.evaluate("browserWindows.bwOpenModal('Modal Dialog')");
        await page.waitFor("JSON.parse(browserWindows.bwState()).children.length === 1", 15000);
        await page.waitFor("document.querySelector('.ferroui-modal-blocker') !== null", 10000);

        // Clicking on disabled main page hits modal blocker and fires got_input_when_disabled.
        await page.click(200, 200);
        await sleep(200);
        const st = await getState(page);
        assert(st.got_input_when_disabled >= 1, `expected got_input_when_disabled >= 1, got ${st.got_input_when_disabled}`);

        await page.evaluate("browserWindows.bwCloseChild(0)");
        await page.waitFor("document.querySelector('.ferroui-modal-blocker') === null", 10000);
        assert(page.errors.length === 0, `unexpected browser errors:\n${page.errors.join("\n")}`);
    } finally {
        await page.close();
    }
}]);

checks.push(["popup blocker falls back to in-page overlay and promotes to real popup", async () => {
    const page = await startPage();
    try {
        // Simulate popup blocker returning null from window.open.
        await page.evaluate("globalThis.__origOpen = window.open; window.open = () => null;");
        await page.evaluate("browserWindows.bwOpenChild('Blocked Window', 120, 120, 360, 260)");
        await page.waitFor("JSON.parse(browserWindows.bwState()).children.length === 1", 15000);

        let st = await getState(page);
        assert(st.children[0].host === "in_page_overlay", `expected in_page_overlay fallback, got ${st.children[0].host}`);
        const hasOverlay = await page.evaluate("document.querySelector('.ferroui-overlay-window') !== null");
        assert(hasOverlay === true, "expected .ferroui-overlay-window in DOM");

        // Restore window.open and click the real overlay titlebar "Open in browser window" button (real user gesture!).
        await page.evaluate("window.open = globalThis.__origOpen;");
        const btnRect = await page.evaluate(`(() => {
            const btn = document.querySelector(".ferroui-overlay-titlebar button[title='Open in browser window']");
            if (!btn) return null;
            const r = btn.getBoundingClientRect();
            return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
        })()`);
        assert(btnRect != null, "expected overlay pop-out button in DOM");
        await page.click(btnRect.x, btnRect.y);
        await page.waitFor("JSON.parse(browserWindows.bwState()).children[0]?.host === 'popup'", 15000);
        await sleep(500);
        st = await getState(page);
        assert(st.children[0].host === "popup", `expected promoted host='popup', got ${st.children[0].host}`);
        assert(st.children[0].popup_open === true, "promoted popup must be open");

        const popups = await waitForPopupTarget(page, 1);
        const popup = await attachPopup(page, popups[0].targetId);
        try {
            const shot = await popup.screenshot();
            assert(hasColorNear(shot, [31, 157, 85]) > 20, "promoted popup did not render live pixels");
        } finally {
            await popup.detach();
        }
        assert(page.errors.length === 0, `unexpected browser errors:\n${page.errors.join("\n")}`);
    } finally {
        await page.close();
    }
}]);

checks.push(["BrowserAppState persists session state and window snapshots across reload and closes stale popups", async () => {
    const page = await startPage();
    try {
        await page.click(100, 74); // open Popup From Click
        await page.waitFor("JSON.parse(browserWindows.bwState()).children.length === 1", 15000);
        await waitForPopupTarget(page, 1);

        const saved = await page.evaluate("browserWindows.bwSaveState('workspace-v1')");
        assert(saved === true, "bwSaveState should return true");

        // Reload main page -> previous child popup must close cleanly and snapshots await restoration!
        await page.evaluate("globalThis.__beforeReload = true;");
        await page.send("Page.reload", {});
        await page.waitFor("!globalThis.__beforeReload", 15000);
        await page.waitForView(900);
        await page.waitFor("globalThis.browserWindows && JSON.parse(browserWindows.bwState()).frames >= 1", 30000);

        const remaining = await findPopupTargets(page);
        assert(remaining.length === 0, `expected old child popups closed on reload, found ${remaining.length}`);

        const customVal = await page.evaluate("browserWindows.bwLoadCustomState()");
        assert(customVal === "workspace-v1", `expected restored custom session state 'workspace-v1', got '${customVal}'`);

        const st = await getState(page);
        assert(st.pending_restore_count >= 1, `expected pending_restore_count >= 1 after reload, got ${st.pending_restore_count}`);
        assert(st.pending_restore_titles.includes("Popup From Click"), `expected saved title in ${JSON.stringify(st.pending_restore_titles)}`);
        assert(page.errors.length === 0, `unexpected browser errors:\n${page.errors.join("\n")}`);
    } finally {
        await page.close();
    }
}]);

checks.push(["SingleView lifetime backward compatibility renders and can still open child browser windows", async () => {
    const page = await startPage("?Lifetime=singleview");
    try {
        const init = await getState(page);
        assert(init.lifetime === "singleview", `expected singleview lifetime, got ${init.lifetime}`);
        assert(init.frames >= 1, `expected frames >= 1 in singleview mode`);

        // Clicking Open Child Window inside a SingleView app still opens a real browser popup!
        await page.click(100, 74);
        await page.waitFor("JSON.parse(browserWindows.bwState()).children.length === 1", 15000);
        const st = await getState(page);
        assert(st.children[0].host === "popup", `expected popup host from singleview, got ${st.children[0].host}`);
        const popups = await waitForPopupTarget(page, 1);
        assert(popups.length === 1, "expected 1 real popup target from singleview app");
        assert(page.errors.length === 0, `unexpected browser errors:\n${page.errors.join("\n")}`);
    } finally {
        await page.close();
    }
}]);

await run(checks);
