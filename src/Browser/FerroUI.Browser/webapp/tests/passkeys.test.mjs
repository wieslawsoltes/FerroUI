import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";

// Passkeys through navigator.credentials (passkeys.ts) against a credential service of the test.
const bundled = await build({
    entryPoints: [new URL("../modules/ferroui/passkeys.ts", import.meta.url).pathname],
    bundle: true, write: false, format: "esm", target: "es2020"
});
const { Passkeys, toBase64Url, fromBase64Url, creationOptionsFromJson, requestOptionsFromJson, credentialToJson } =
    await import(`data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString("base64")}`);

const bytes = (...values) => new Uint8Array(values).buffer;

function installBrowser({ parse = false, toJSON = false, conditional, answer }) {
    const calls = [];
    globalThis.PublicKeyCredential = parse
        ? { parseCreationOptionsFromJSON: json => ({ parsed: "creation", json }), parseRequestOptionsFromJSON: json => ({ parsed: "request", json }) }
        : {};
    if (conditional !== undefined) {
        globalThis.PublicKeyCredential.isConditionalMediationAvailable =
            typeof conditional === "function" ? conditional : () => Promise.resolve(conditional);
    }
    Object.defineProperty(globalThis, "navigator", {
        configurable: true,
        value: { credentials: {
            create: options => { calls.push(["create", options]); return answer(options, toJSON); },
            get: options => { calls.push(["get", options]); return answer(options, toJSON); }
        } }
    });
    return calls;
}

function attestation() {
    return {
        id: "Y3JlZA", rawId: bytes(0x63, 0x72, 0x65, 0x64), type: "public-key", authenticatorAttachment: "platform",
        getClientExtensionResults: () => ({ credProps: { rk: true } }),
        response: {
            clientDataJSON: bytes(1, 2, 3), attestationObject: bytes(4, 5),
            getTransports: () => ["internal", "hybrid"], getAuthenticatorData: () => bytes(6), getPublicKey: () => bytes(7), getPublicKeyAlgorithm: () => -7
        }
    };
}

function assertion() {
    return {
        id: "Y3JlZA", rawId: bytes(0x63, 0x72, 0x65, 0x64), type: "public-key", authenticatorAttachment: null,
        getClientExtensionResults: () => ({}),
        response: { clientDataJSON: bytes(1), authenticatorData: bytes(2), signature: bytes(0xfb, 0xff), userHandle: bytes(0x75, 0x73, 0x65, 0x72) }
    };
}

test("base64url round-trips without padding", () => {
    assert.equal(toBase64Url(bytes(0xfb, 0xff)), "-_8");
    assert.deepEqual([...new Uint8Array(fromBase64Url("-_8"))], [0xfb, 0xff]);
    assert.deepEqual([...new Uint8Array(fromBase64Url(""))], []);
    assert.throws(() => fromBase64Url("a+b/"), TypeError);
});

test("the binary members of the options are converted where the browser has no JSON helpers", () => {
    const creation = creationOptionsFromJson({
        rp: { id: "example.com", name: "Example" }, user: { id: "dXNlcg", name: "ana", displayName: "Ana" },
        challenge: "Y2hhbGxlbmdl", pubKeyCredParams: [{ type: "public-key", alg: -7 }],
        excludeCredentials: [{ type: "public-key", id: "Y3JlZA", transports: ["internal"] }]
    });
    assert.equal(new TextDecoder().decode(creation.challenge), "challenge");
    assert.equal(new TextDecoder().decode(creation.user.id), "user");
    assert.equal(creation.user.displayName, "Ana");
    assert.equal(new TextDecoder().decode(creation.excludeCredentials[0].id), "cred");
    assert.deepEqual(creation.excludeCredentials[0].transports, ["internal"]);

    const request = requestOptionsFromJson({ rpId: "example.com", challenge: "Y2hhbGxlbmdl", allowCredentials: [] });
    assert.equal(new TextDecoder().decode(request.challenge), "challenge");
    assert.deepEqual(request.allowCredentials, []);
    assert.equal(request.rpId, "example.com");
});

test("a credential without toJSON is written as the WebAuthn JSON", () => {
    const registration = credentialToJson(attestation());
    assert.deepEqual(registration, {
        id: "Y3JlZA", rawId: "Y3JlZA", type: "public-key", authenticatorAttachment: "platform",
        clientExtensionResults: { credProps: { rk: true } },
        response: { clientDataJSON: "AQID", attestationObject: "BAU", transports: ["internal", "hybrid"], authenticatorData: "Bg", publicKey: "Bw", publicKeyAlgorithm: -7 }
    });
    const signIn = credentialToJson(assertion());
    assert.deepEqual(signIn.response, { clientDataJSON: "AQ", authenticatorData: "Ag", signature: "-_8", userHandle: "dXNlcg" });
    assert.equal(signIn.authenticatorAttachment, undefined);
});

test("create converts the options, calls the browser before it returns and answers with the JSON", async () => {
    const calls = installBrowser({ answer: () => Promise.resolve(attestation()) });
    const pending = Passkeys.create(JSON.stringify({ rp: { id: "example.com", name: "E" }, user: { id: "dXNlcg", name: "a", displayName: "A" }, challenge: "Y2hhbGxlbmdl", pubKeyCredParams: [] }));
    assert.equal(calls.length, 1);
    assert.equal(calls[0][0], "create");
    assert.ok(calls[0][1].publicKey.challenge instanceof ArrayBuffer);
    const result = await pending;
    assert.equal(Passkeys.resultId(result), "Y3JlZA");
    assert.equal(Passkeys.resultUserHandle(result), undefined);
    assert.equal(JSON.parse(Passkeys.resultJson(result)).response.attestationObject, "BAU");
});

test("the browser's JSON helpers are used where it has them", async () => {
    const calls = installBrowser({ parse: true, answer: () => Promise.resolve({ toJSON: () => ({ id: "aWQ", response: { userHandle: "dXNlcg" } }) }) });
    const result = await Passkeys.get(JSON.stringify({ rpId: "example.com", challenge: "Y2hhbGxlbmdl" }));
    assert.deepEqual(calls[0][1], { publicKey: { parsed: "request", json: { rpId: "example.com", challenge: "Y2hhbGxlbmdl" } } });
    assert.equal(Passkeys.resultId(result), "aWQ");
    assert.equal(Passkeys.resultUserHandle(result), "dXNlcg");
});

test("a refusal of the browser and options that do not parse reject with their names", async () => {
    installBrowser({ answer: () => Promise.reject(new DOMException("The operation either timed out or was not allowed.", "NotAllowedError")) });
    await assert.rejects(Passkeys.get(JSON.stringify({ challenge: "Y2hhbGxlbmdl" })), error => error.name === "NotAllowedError");
    await assert.rejects(Passkeys.get("{"), error => error.name === "SyntaxError");
    await assert.rejects(Passkeys.get(JSON.stringify({ challenge: "a+b" })), error => error.name === "TypeError");
    installBrowser({ answer: () => Promise.resolve(null) });
    await assert.rejects(Passkeys.get(JSON.stringify({ challenge: "Y2hhbGxlbmdl" })), error => error.name === "NotAllowedError");
});

test("passkeys are supported with WebAuthn in a secure context", () => {
    installBrowser({ answer: () => Promise.resolve(null) });
    globalThis.isSecureContext = true;
    assert.equal(Passkeys.isSupported(), true);
    globalThis.isSecureContext = false;
    assert.equal(Passkeys.isSupported(), false);
    globalThis.isSecureContext = true;
    delete globalThis.PublicKeyCredential;
    assert.equal(Passkeys.isSupported(), false);
});

// A conditional request of the browser: waits until the test settles it or its signal aborts.
function waitingAnswer() {
    const waiting = {};
    waiting.answer = options => new Promise((resolve, reject) => {
        waiting.resolve = resolve;
        options.signal?.addEventListener("abort", () => reject(options.signal.reason ?? new DOMException("aborted", "AbortError")));
    });
    return waiting;
}

const requestJson = JSON.stringify({ rpId: "example.com", challenge: "Y2hhbGxlbmdl", allowCredentials: [] });

test("conditional mediation is available only where the browser says so", async () => {
    globalThis.isSecureContext = true;
    installBrowser({ conditional: true, answer: () => Promise.resolve(null) });
    assert.equal(await Passkeys.isConditionalMediationAvailable(), true);
    installBrowser({ conditional: false, answer: () => Promise.resolve(null) });
    assert.equal(await Passkeys.isConditionalMediationAvailable(), false);
    installBrowser({ conditional: () => Promise.reject(new Error("failed")), answer: () => Promise.resolve(null) });
    assert.equal(await Passkeys.isConditionalMediationAvailable(), false);
    installBrowser({ answer: () => Promise.resolve(null) });
    assert.equal(await Passkeys.isConditionalMediationAvailable(), false);
    installBrowser({ conditional: true, answer: () => Promise.resolve(null) });
    globalThis.isSecureContext = false;
    assert.equal(await Passkeys.isConditionalMediationAvailable(), false);
    globalThis.isSecureContext = true;
});

test("a conditional request asks the browser with conditional mediation and an abort signal", async () => {
    const waiting = waitingAnswer();
    const calls = installBrowser({ conditional: true, answer: options => waiting.answer(options) });
    const pending = Passkeys.getConditional(requestJson, 1);
    // The browser is asked once the availability is known.
    await new Promise(resolve => setTimeout(resolve, 0));
    assert.equal(calls.length, 1);
    const [kind, options] = calls[0];
    assert.equal(kind, "get");
    assert.equal(options.mediation, "conditional");
    assert.ok(options.signal instanceof AbortSignal);
    assert.equal(new TextDecoder().decode(options.publicKey.challenge), "challenge");

    // The user picks a passkey from the suggestions of the field.
    waiting.resolve(assertion());
    const result = await pending;
    assert.equal(Passkeys.resultId(result), "Y3JlZA");
    assert.equal(Passkeys.resultUserHandle(result), "dXNlcg");
    // A settled request is not aborted.
    Passkeys.abortConditional(1);
    assert.equal(options.signal.aborted, false);
});

test("an aborted conditional request rejects with AbortError, before or after the browser is asked", async () => {
    const waiting = waitingAnswer();
    const calls = installBrowser({ conditional: true, answer: options => waiting.answer(options) });
    const asked = Passkeys.getConditional(requestJson, 2);
    await new Promise(resolve => setTimeout(resolve, 0));
    Passkeys.abortConditional(2);
    await assert.rejects(asked, error => error.name === "AbortError");
    assert.equal(calls[0][1].signal.aborted, true);

    // Aborted while the availability is checked: the browser is never asked.
    const early = Passkeys.getConditional(requestJson, 3);
    Passkeys.abortConditional(3);
    await assert.rejects(early, error => error.name === "AbortError");
    assert.equal(calls.length, 1);
});

test("a conditional request where the browser has no conditional mediation is not supported", async () => {
    const calls = installBrowser({ conditional: false, answer: () => Promise.resolve(assertion()) });
    await assert.rejects(Passkeys.getConditional(requestJson, 4), error => error.name === "NotSupportedError");
    installBrowser({ answer: () => Promise.resolve(assertion()) });
    await assert.rejects(Passkeys.getConditional(requestJson, 5), error => error.name === "NotSupportedError");
    await assert.rejects(Passkeys.getConditional("{", 6), error => error.name === "SyntaxError");
    assert.equal(calls.length, 0);
});
