// The data of the system notifications (notificationData.ts, #1276, #1868): the tags of the
// browser, which notifications a removal closes, what a click does and the arguments a click puts
// in the address of a page it opens. The browser checks cover showing them.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { browserTag, matchesRemoval, clickOf, launchAddress, launchArgumentOf, pageOf } from "./modules/ferroui/notificationData";' +
            'export { NotificationHelper } from "./modules/ferroui/notifications";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "notifications-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const { browserTag, matchesRemoval, clickOf, launchAddress, launchArgumentOf, pageOf, NotificationHelper } =
    await import("data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64"));

const data = {
    ferroui: true,
    session: "s1",
    id: 3,
    argument: "meeting=42",
    buttons: [
        { argument: "action=open", uri: "" },
        { argument: "", uri: "https://example.com/agenda" },
        { argument: "action=read", uri: "", background: true },
    ],
    tag: "t",
    group: "g",
};

test("the tag of the browser replaces what the application replaces", () => {
    assert.equal(browserTag("s1", 7, "", ""), "ferroui#s1#7");
    assert.equal(browserTag("s1", 7, "", "g"), "ferroui#s1#7");
    // The ids start again in every page: an earlier page's notification is not replaced by id.
    assert.notEqual(browserTag("s2", 7, "", ""), browserTag("s1", 7, "", ""));
    assert.equal(browserTag("s1", 7, "t", ""), "ferroui::t");
    assert.equal(browserTag("s2", 8, "t", "g"), browserTag("s1", 7, "t", "g"));
    // A group and a tag cannot run into each other.
    assert.notEqual(browserTag("s1", 1, "b:c", "a"), browserTag("s1", 1, "c", "a:b"));
});

test("a removal closes what matches it and never a notification of others", () => {
    assert.equal(matchesRemoval(data, 0, "s1", 3, "", ""), true);
    assert.equal(matchesRemoval(data, 0, "s1", 4, "", ""), false);
    // An id of another page.
    assert.equal(matchesRemoval(data, 0, "s2", 3, "", ""), false);
    assert.equal(matchesRemoval(data, 1, "s2", 0, "t", ""), true);
    assert.equal(matchesRemoval(data, 2, "s2", 0, "t", "g"), true);
    assert.equal(matchesRemoval(data, 2, "s2", 0, "t", "h"), false);
    assert.equal(matchesRemoval(data, 3, "s2", 0, "", "g"), true);
    assert.equal(matchesRemoval(data, 4, "s2", 0, "", ""), true);
    assert.equal(matchesRemoval({ id: 3 }, 4, "s1", 0, "", ""), false);
    assert.equal(matchesRemoval(null, 4, "s1", 0, "", ""), false);
});

test("a click delivers the arguments of its button or of the notification, or opens the invoke URI", () => {
    const whole = { argument: "meeting=42", uri: "", background: false };
    assert.deepEqual(clickOf(data, ""), whole);
    assert.deepEqual(clickOf(data, undefined), whole);
    // A notification of an earlier version has no word on the background.
    assert.deepEqual(clickOf(data, "0"), { argument: "action=open", uri: "", background: false });
    assert.deepEqual(clickOf(data, "1"), { argument: "", uri: "https://example.com/agenda", background: false });
    assert.deepEqual(clickOf(data, "2"), { argument: "action=read", uri: "", background: true });
    assert.deepEqual(clickOf(data, "7"), whole);
    assert.equal(clickOf({ id: 1 }, "0"), null);
});

test("a click goes to a page of the application, never to one of another application of the origin", () => {
    const scope = "https://example.com/chat/";
    const page = (path, state = {}) => ({ url: "https://example.com" + path, ...state });
    const [a, b] = [page("/chat/?a"), page("/chat/?b")];
    assert.equal(pageOf([a, b], [page("/docs/"), a, b], scope), a);
    // The page in front, else one the user sees.
    const [seen, front] = [page("/chat/", { visibilityState: "visible" }), page("/chat/", { focused: true })];
    assert.equal(pageOf([a, seen, front], [], scope), front);
    assert.equal(pageOf([a, seen], [], scope), seen);
    // A page that was reloaded without the worker.
    assert.equal(pageOf([], [page("/docs/", { focused: true }), b], scope), b);
    assert.equal(pageOf([], [page("/docs/"), page("/chatter/")], scope), undefined);
    assert.equal(pageOf([], [], scope), undefined);
});

// The browser as the page sees it: a worker that shows after a while, or the Notification of the
// page.
function browser(t, { controlled }) {
    const log = [];
    const notifications = new Map();
    class FakeNotification {
        constructor(title, options) {
            Object.assign(this, options, { title });
            const old = notifications.get(options.tag);
            notifications.set(options.tag, this);
            log.push(`${old === undefined ? "show" : "replace"} ${title}${options.renotify ? " alert" : ""}`);
        }

        close() {
            if (notifications.get(this.tag) === this) notifications.delete(this.tag);
            log.push(`close ${this.title}`);
        }
    }
    const later = async () => await new Promise(resolve => setTimeout(resolve, 5));
    const registration = {
        showNotification: async (title, options) => {
            await later();
            new FakeNotification(title, options);
        },
        getNotifications: async () => {
            await later();
            return [...notifications.values()];
        },
    };
    const serviceWorker = { controller: controlled ? {} : null, getRegistration: async () => registration };
    for (const [name, value] of Object.entries({ Notification: FakeNotification, navigator: { serviceWorker } })) {
        const before = Object.getOwnPropertyDescriptor(globalThis, name);
        Object.defineProperty(globalThis, name, { value, configurable: true });
        t.after(() => before === undefined ? delete globalThis[name] : Object.defineProperty(globalThis, name, before));
    }
    const show = (id, title, { tag = "", flags = 0, icon = "", buttons = [] } = {}) =>
        NotificationHelper.show(id, [title, "", tag, "", icon, "", ""], flags, -1, buttons);
    const settle = async () => await new Promise(resolve => setTimeout(resolve, 80));
    return { log, notifications, show, settle };
}

test("what the worker shows and closes happens in the order of the calls", async t => {
    const { log, notifications, show, settle } = browser(t, { controlled: true });
    assert.equal(show(1, "A", { tag: "chat" }), "");
    show(2, "B", { tag: "chat" });
    show(3, "C", { tag: "chat", flags: 1 });
    show(4, "D", { buttons: ["Read", "action=read", "", "", "1", "Open", "action=open", "", "", ""] });
    NotificationHelper.remove(1, 0, "chat", "");
    await settle();
    // A silent one replaces without an alert, and the removal finds what was shown before it.
    assert.deepEqual(log, ["show A alert", "replace B alert", "replace C", "show D alert", "close C"]);
    const [left] = notifications.values();
    assert.deepEqual(left.actions, [{ action: "0", title: "Read" }, { action: "1", title: "Open" }]);
    assert.deepEqual(left.data.buttons.map(button => button.background), [true, false]);
});

test("a round icon is cut before the page shows the notification, which a removal still finds", async t => {
    const { log, show, settle } = browser(t, { controlled: false });
    // The address of the icon does not let the page read it: the icon is shown as it is.
    const fetched = [];
    t.mock.method(globalThis, "fetch", async address => {
        fetched.push(address);
        throw new TypeError("blocked");
    });
    assert.equal(show(1, "Plain"), "");
    assert.deepEqual(log, ["show Plain alert"]);
    show(2, "Round", { tag: "chat", icon: "ada.png", flags: 4 });
    show(3, "Next", { tag: "chat" });
    assert.equal(log.length, 1);
    await settle();
    assert.deepEqual(fetched, ["ada.png"]);
    assert.deepEqual(log.slice(1), ["show Round alert", "replace Next alert"]);
    show(4, "Gone", { icon: "ada.png", flags: 4 });
    NotificationHelper.remove(0, 4, "", "");
    await settle();
    assert.deepEqual(log.slice(3), ["show Gone alert", "close Gone"]);
});

test("a page a click opens has the arguments in its fragment, taken out once", () => {
    const address = launchAddress("https://example.com/app/", "meeting=42;action=open");
    const url = new URL(address);
    assert.equal(url.origin + url.pathname + url.search, "https://example.com/app/");
    assert.deepEqual(launchArgumentOf(url.hash), { argument: "meeting=42;action=open", rest: "" });
    assert.deepEqual(launchArgumentOf("#ferroui-notification=a%26b&view=2"), { argument: "a&b", rest: "view=2" });
    assert.equal(launchArgumentOf(""), null);
    assert.equal(launchArgumentOf("#/settings"), null);
    assert.equal(launchArgumentOf("#ferroui-notification=%E0%A4%A"), null);
});
