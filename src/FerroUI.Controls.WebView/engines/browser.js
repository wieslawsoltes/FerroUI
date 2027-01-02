// The web engine of the browser: an iframe.
//
// The frame is sandboxed without `allow-same-origin`, so a page in it can never reach the
// application, also after navigating itself to the origin of the application. A document given
// as text carries the bridge; a page from an address has none, so scripts and messages are
// refused for it, and the browser does not report its navigations inside the frame.
//
// An application may leave a page its own origin (ACCESS_OWN_ORIGIN): its cookies and storage work
// then, and the sandbox keeps what is left. A page of the origin of the application never gets it:
// with scripts and that origin it could take the sandbox away. A document of the application
// itself (ACCESS_DOCUMENT) is shown without a sandbox, which the viewer of a PDF file needs, and
// only from a `blob:` address, which only the application can make.
//
// A page that posts messages to the window it is in (`parent.postMessage`) is heard without the
// bridge: the application gets the message with the origin the browser gives for it.

const SANDBOX = "allow-scripts allow-forms allow-popups";
const OWN_ORIGIN = " allow-same-origin allow-modals allow-popups-to-escape-sandbox allow-storage-access-by-user-activation";
const PERMISSIONS = "autoplay; camera; clipboard-write; encrypted-media; fullscreen; geolocation; microphone; picture-in-picture; web-share";
const ACCESS_OWN_ORIGIN = 1;
const ACCESS_DOCUMENT = 2;
const PROBE_MILLISECONDS = 1000;

export class WebFrame {
    constructor(bridgeScript, access, onLoad, onMessage, onResult, onTitle, onStatus, onNewWindow, onForeignMessage) {
        this.bridgeScript = bridgeScript;
        this.access = access;
        this.onResult = onResult;
        this.hasBridge = false;
        // The origin of the page without the bridge that posted the last message.
        this.pageOrigin = null;
        this.pending = new Set();
        this.probe = 0;
        this.isProbeAnswered = false;
        this.frame = document.createElement("iframe");
        this.frame.setAttribute("sandbox", SANDBOX);
        this.frame.style.border = "0";
        this.frame.style.width = "100%";
        this.frame.style.height = "100%";

        this.loadListener = () => {
            this.probeDocument();
            onLoad();
        };
        this.messageListener = (event) => {
            if (event.source !== this.frame.contentWindow || !event.data) {
                return;
            }
            const data = event.data;
            if (data.ferrouiWebView !== true) {
                let json;
                try {
                    json = JSON.stringify(data);
                } catch {
                    return;
                }
                if (json !== undefined && !this.hasBridge) {
                    this.pageOrigin = event.origin;
                    onForeignMessage(event.origin, json);
                }
                return;
            }
            if (data.type === "ready") {
                this.hasBridge = true;
                onTitle(String(data.title));
            } else if (data.type === "pong" && data.probe === this.probe) {
                this.isProbeAnswered = true;
                this.hasBridge = true;
            } else if (data.type === "message") {
                onMessage(String(data.text));
            } else if (data.type === "result" && this.pending.delete(data.id)) {
                onResult(data.id, String(data.text));
            } else if (data.type === "title") {
                onTitle(String(data.title));
            } else if (data.type === "status") {
                onStatus(String(data.text));
            } else if (data.type === "newWindow") {
                onNewWindow(String(data.uri), data.isUserInitiated === true);
            }
        };
        this.frame.addEventListener("load", this.loadListener);
        window.addEventListener("message", this.messageListener);
    }

    get element() {
        return this.frame;
    }

    failPending(message) {
        const pending = [...this.pending];
        this.pending.clear();
        for (const id of pending) {
            this.onResult(id, "e" + message);
        }
    }

    // The page can navigate itself to a document without a bridge, which no event reports:
    // after each load the bridge has to answer, or what waits for it is told.
    probeDocument() {
        const probe = ++this.probe;
        this.isProbeAnswered = false;
        if (this.frame.contentWindow) {
            this.frame.contentWindow.postMessage({ ferrouiWebView: true, type: "ping", probe }, "*");
        }
        clearTimeout(this.probeTimer);
        this.probeTimer = setTimeout(() => {
            if (probe === this.probe && !this.isProbeAnswered) {
                this.hasBridge = false;
                this.failPending("the page has no script bridge");
            }
        }, PROBE_MILLISECONDS);
    }

    beginDocument() {
        this.probe++;
        clearTimeout(this.probeTimer);
        this.hasBridge = false;
        this.pageOrigin = null;
        this.failPending("the document was replaced");
    }

    // The sandbox of a frame counts from its next navigation on.
    allow(uri) {
        let target;
        try {
            target = uri === null ? null : new URL(uri, document.baseURI);
        } catch {
            target = null;
        }
        if (this.access === ACCESS_DOCUMENT && target?.protocol === "blob:") {
            this.frame.removeAttribute("sandbox");
            this.frame.removeAttribute("allow");
            return true;
        }
        const own = this.access === ACCESS_OWN_ORIGIN && target !== null &&
            (target.protocol === "https:" || target.protocol === "http:") && target.origin !== window.location.origin;
        this.frame.setAttribute("sandbox", own ? SANDBOX + OWN_ORIGIN : SANDBOX);
        if (own) {
            this.frame.setAttribute("allow", PERMISSIONS);
        } else {
            this.frame.removeAttribute("allow");
        }
        return this.access !== ACCESS_DOCUMENT;
    }

    navigate(uri) {
        this.beginDocument();
        if (!this.allow(uri)) {
            return;
        }
        this.frame.removeAttribute("srcdoc");
        this.frame.src = uri;
    }

    navigateToString(html) {
        this.beginDocument();
        if (!this.allow(null)) {
            return;
        }
        this.frame.removeAttribute("src");
        this.frame.srcdoc = html;
    }

    reload() {
        this.beginDocument();
        if (this.frame.hasAttribute("srcdoc")) {
            this.frame.srcdoc = this.frame.getAttribute("srcdoc");
        } else if (this.frame.hasAttribute("src")) {
            this.frame.src = this.frame.getAttribute("src");
        }
    }

    executeScript(id, script) {
        if (!this.hasBridge) {
            this.onResult(id, "ethe page has no script bridge");
            return;
        }
        this.pending.add(id);
        this.frame.contentWindow.postMessage({ ferrouiWebView: true, type: "script", id, script }, "*");
    }

    // A page without the bridge gets the value itself, as from any window it is in, and only when
    // it is a page of the origin the message is for: that of the page that posted to the application
    // (the address may have led to another origin), else that of the address.
    postMessage(json) {
        if (this.hasBridge) {
            this.frame.contentWindow.postMessage({ ferrouiWebView: true, type: "deliver", json }, "*");
        } else if (this.access === ACCESS_OWN_ORIGIN && this.frame.hasAttribute("src") && this.frame.contentWindow) {
            const target = this.pageOrigin ?? new URL(this.frame.src).origin;
            if (target !== "null") {
                this.frame.contentWindow.postMessage(JSON.parse(json), target);
            }
        }
    }

    close() {
        this.probe++;
        clearTimeout(this.probeTimer);
        this.frame.removeEventListener("load", this.loadListener);
        window.removeEventListener("message", this.messageListener);
        this.failPending("the web view was closed");
        this.frame.remove();
    }
}

// The part of the bridge that talks to the application through `postMessage`. It is added to
// the script of `document_script`, which defines `window.chrome.webview`.
export function frameBridge() {
    return "(function(){" +
        "var send=function(m){m.ferrouiWebView=true;parent.postMessage(m,'*');};" +
        "window.addEventListener('message',function(e){" +
        "if(e.source!==parent||!e.data||e.data.ferrouiWebView!==true)return;" +
        "if(e.data.type==='ping'){send({type:'pong',probe:e.data.probe});}" +
        "else if(e.data.type==='deliver'){window.chrome.webview.__ferrouiDeliver(e.data.json);}" +
        "else if(e.data.type==='script'){var text;" +
        "try{text=(0,eval)(e.data.script);}catch(error){text='e'+String(error);}" +
        "send({type:'result',id:e.data.id,text:text});}" +
        "});" +
        "var title=function(){send({type:'title',title:document.title});};" +
        "document.addEventListener('DOMContentLoaded',function(){" +
        "title();var t=document.querySelector('title');" +
        "if(t)new MutationObserver(title).observe(t,{childList:true,characterData:true,subtree:true});" +
        "});" +
        // The link under the pointer, and links and window.open that ask for a new window: the
        // frame opens no window of the browser, the application decides.
        "var last='';var status=function(text){if(text!==last){last=text;send({type:'status',text:text});}};" +
        "var link=function(node){while(node&&!((node.tagName==='A'||node.tagName==='AREA')&&typeof node.href==='string'&&node.href))node=node.parentElement;return node;};" +
        "document.addEventListener('mouseover',function(e){var a=link(e.target);status(a?a.href:'');},true);" +
        "document.addEventListener('mouseout',function(e){if(!e.relatedTarget)status('');},true);" +
        "document.addEventListener('click',function(e){var a=link(e.target);if(!a)return;" +
        "var t=(a.getAttribute('target')||'').toLowerCase();" +
        "if(t&&t!=='_self'&&t!=='_parent'&&t!=='_top'){e.preventDefault();" +
        "send({type:'newWindow',uri:a.href,isUserInitiated:true});}},true);" +
        "window.open=function(uri){send({type:'newWindow',uri:uri?String(new URL(String(uri),document.baseURI)):''," +
        "isUserInitiated:!!(navigator.userActivation&&navigator.userActivation.isActive)});return null;};" +
        "send({type:'ready',title:document.title});" +
        "})();";
}

// Signs in in a popup window of the browser: it ends when the popup is at the callback address
// (an address of the application's own origin, where the popup can be read again), with
// `done(0, address)`, or when the user closes it, with `done(1, "")`. Returns false when the
// browser blocked the popup.
export function openAuthentication(requestUri, callbackUri, done) {
    let target;
    try {
        target = new URL(callbackUri, window.location.href);
    } catch (error) {
        return false;
    }
    const popup = window.open(requestUri, "ferrouiSignIn", "popup,width=480,height=640");
    if (!popup) {
        return false;
    }
    const base = target.pathname.replace(/\/$/, "");
    const timer = setInterval(() => {
        if (popup.closed) {
            clearInterval(timer);
            done(1, "");
            return;
        }
        let href;
        try {
            // Throws while the popup shows a page of another origin.
            href = popup.location.href;
        } catch (error) {
            return;
        }
        if (!href || href === "about:blank") {
            return;
        }
        const at = new URL(href);
        const path = at.pathname.replace(/\/$/, "");
        if (at.origin === target.origin && (path === base || path.startsWith(base + "/"))) {
            clearInterval(timer);
            popup.close();
            done(0, href);
        }
    }, 200);
    return true;
}
