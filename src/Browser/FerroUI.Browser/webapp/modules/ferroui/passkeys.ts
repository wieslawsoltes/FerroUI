// Passkeys through the credential service of the browser (#1821): navigator.credentials.create
// and get with `publicKey` options.
//
// The framework hands over the WebAuthn JSON of the options (PublicKeyCredentialCreationOptionsJSON,
// PublicKeyCredentialRequestOptionsJSON) and gets the JSON of the result (RegistrationResponseJSON,
// AuthenticationResponseJSON). The browser's own JSON helpers (PublicKeyCredential.
// parseCreationOptionsFromJSON, parseRequestOptionsFromJSON, toJSON of the credential) are used
// where the browser has them; elsewhere the base64url members are converted here. `create` and `get`
// call the browser before they return, so a call made from a click keeps the user's activation.
//
// Conditional mediation (getConditional): navigator.credentials.get({ mediation: "conditional" }),
// which lists the passkeys of the page in the autofill suggestions of an input whose autocomplete
// ends in `webauthn`: the sign-in fields of the autofill form mirror (autofill.ts), which the
// framework gives that token while the request waits. It needs no user activation; the framework
// aborts it (abortConditional) before a modal call, for a new conditional request, when its future
// is dropped and when the view goes.
//
// The answer is a promise the framework awaits through CompletionHelper; a rejection carries the
// name of the DOMException (NotAllowedError, InvalidStateError, ...), which the framework maps to
// its CredentialError.

export interface PasskeyResult {
    id: string;
    userHandle?: string;
    json: string;
}

interface Json { [key: string]: any }

export function toBase64Url(buffer: ArrayBuffer | ArrayBufferView): string {
    const bytes = buffer instanceof ArrayBuffer
        ? new Uint8Array(buffer)
        : new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    let binary = "";
    for (let index = 0; index < bytes.length; index++) {
        binary += String.fromCharCode(bytes[index]);
    }
    return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export function fromBase64Url(text: string): ArrayBuffer {
    if (typeof text !== "string" || !/^[A-Za-z0-9_-]*$/.test(text)) {
        throw new TypeError("A binary member of the options is not base64url");
    }
    const base64 = text.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((text.length + 3) % 4);
    const binary = atob(base64);
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index++) {
        bytes[index] = binary.charCodeAt(index);
    }
    return bytes.buffer;
}

function descriptors(list: Json[] | undefined): Json[] | undefined {
    return list?.map((descriptor) => ({ ...descriptor, id: fromBase64Url(descriptor.id) }));
}

// The creation options of the browser from their JSON, for a browser without
// parseCreationOptionsFromJSON.
export function creationOptionsFromJson(json: Json): Json {
    const options: Json = { ...json, challenge: fromBase64Url(json.challenge), user: { ...json.user, id: fromBase64Url(json.user?.id) } };
    if (json.excludeCredentials !== undefined) {
        options.excludeCredentials = descriptors(json.excludeCredentials);
    }
    return options;
}

// The request options of the browser from their JSON, for a browser without
// parseRequestOptionsFromJSON.
export function requestOptionsFromJson(json: Json): Json {
    const options: Json = { ...json, challenge: fromBase64Url(json.challenge) };
    if (json.allowCredentials !== undefined) {
        options.allowCredentials = descriptors(json.allowCredentials);
    }
    return options;
}

function optional<T>(call: () => T): T | undefined {
    try {
        return call();
    } catch {
        return undefined;
    }
}

// The JSON of a credential, for a browser without toJSON: RegistrationResponseJSON for an
// attestation response, AuthenticationResponseJSON for an assertion response.
export function credentialToJson(credential: any): Json {
    const response = credential.response;
    const json: Json = {
        id: credential.id,
        rawId: toBase64Url(credential.rawId),
        type: credential.type,
        clientExtensionResults: optional(() => credential.getClientExtensionResults()) ?? {}
    };
    if (credential.authenticatorAttachment !== undefined && credential.authenticatorAttachment !== null) {
        json.authenticatorAttachment = credential.authenticatorAttachment;
    }
    if (response.attestationObject !== undefined) {
        const registration: Json = {
            clientDataJSON: toBase64Url(response.clientDataJSON),
            attestationObject: toBase64Url(response.attestationObject),
            transports: optional(() => response.getTransports()) ?? []
        };
        const authenticatorData = optional(() => response.getAuthenticatorData());
        if (authenticatorData) { registration.authenticatorData = toBase64Url(authenticatorData); }
        const publicKey = optional(() => response.getPublicKey());
        if (publicKey) { registration.publicKey = toBase64Url(publicKey); }
        const algorithm = optional(() => response.getPublicKeyAlgorithm());
        if (typeof algorithm === "number") { registration.publicKeyAlgorithm = algorithm; }
        json.response = registration;
    } else {
        const assertion: Json = {
            clientDataJSON: toBase64Url(response.clientDataJSON),
            authenticatorData: toBase64Url(response.authenticatorData),
            signature: toBase64Url(response.signature)
        };
        if (response.userHandle) { assertion.userHandle = toBase64Url(response.userHandle); }
        json.response = assertion;
    }
    return json;
}

function resultOf(credential: any): PasskeyResult {
    if (credential === null || credential === undefined) {
        throw new DOMException("The browser returned no credential", "NotAllowedError");
    }
    const json: Json = typeof credential.toJSON === "function" ? credential.toJSON() : credentialToJson(credential);
    const userHandle = json.response?.userHandle;
    return { id: json.id, userHandle: typeof userHandle === "string" && userHandle.length > 0 ? userHandle : undefined, json: JSON.stringify(json) };
}

// The conditional requests that wait, by the number the framework gave them.
const conditionalRequests = new Map<number, AbortController>();

function requestOptions(optionsJson: string): any {
    const json = JSON.parse(optionsJson) as Json;
    const parse = (PublicKeyCredential as any).parseRequestOptionsFromJSON;
    return typeof parse === "function" ? parse.call(PublicKeyCredential, json) : requestOptionsFromJson(json);
}

export class Passkeys {
    // Whether the page can use passkeys: WebAuthn in a secure context.
    public static isSupported(): boolean {
        return typeof PublicKeyCredential !== "undefined" &&
            typeof navigator !== "undefined" &&
            typeof navigator.credentials?.create === "function" &&
            globalThis.isSecureContext;
    }

    // Creates a passkey. The browser is called before this returns.
    public static async create(optionsJson: string): Promise<PasskeyResult> {
        try {
            const json = JSON.parse(optionsJson) as Json;
            const parse = (PublicKeyCredential as any).parseCreationOptionsFromJSON;
            const publicKey = typeof parse === "function" ? parse.call(PublicKeyCredential, json) : creationOptionsFromJson(json);
            return await navigator.credentials.create({ publicKey }).then(resultOf);
        } catch (error: unknown) {
            return await Promise.reject(error);
        }
    }

    // Signs in with a passkey. The browser is called before this returns.
    public static async get(optionsJson: string): Promise<PasskeyResult> {
        try {
            const publicKey = requestOptions(optionsJson);
            return await navigator.credentials.get({ publicKey }).then(resultOf);
        } catch (error: unknown) {
            return await Promise.reject(error);
        }
    }

    // Whether the browser lists passkeys in its autofill suggestions (conditional mediation).
    public static async isConditionalMediationAvailable(): Promise<boolean> {
        try {
            if (!Passkeys.isSupported()) return await Promise.resolve(false);
            const check = (PublicKeyCredential as any).isConditionalMediationAvailable;
            if (typeof check !== "function") return await Promise.resolve(false);
            return await Promise.resolve(check.call(PublicKeyCredential)).then((available: unknown) => available === true, () => false);
        } catch {
            return await Promise.resolve(false);
        }
    }

    // Signs in with a passkey the user picks from the autofill suggestions, as conditional request
    // `request`. Waits until the user picks one or abortConditional ends it (AbortError); rejects
    // with NotSupportedError where the browser has no conditional mediation.
    public static async getConditional(optionsJson: string, request: number): Promise<PasskeyResult> {
        const controller = new AbortController();
        conditionalRequests.set(request, controller);
        const settle = () => {
            if (conditionalRequests.get(request) === controller) conditionalRequests.delete(request);
        };
        let publicKey: any;
        try {
            publicKey = requestOptions(optionsJson);
        } catch (error: unknown) {
            settle();
            return await Promise.reject(error);
        }
        return await Passkeys.isConditionalMediationAvailable()
            .then(async (available) => {
                if (controller.signal.aborted) throw new DOMException("The request was aborted", "AbortError");
                if (!available) throw new DOMException("The browser has no conditional mediation", "NotSupportedError");
                const options: any = { mediation: "conditional", publicKey, signal: controller.signal };
                return await navigator.credentials.get(options);
            })
            .then(resultOf)
            .finally(settle);
    }

    // Ends conditional request `request`: its promise rejects with AbortError. Nothing when it has
    // settled.
    public static abortConditional(request: number): void {
        const controller = conditionalRequests.get(request);
        if (controller === undefined) return;
        conditionalRequests.delete(request);
        controller.abort();
    }

    public static resultId(result: PasskeyResult): string {
        return result.id;
    }

    public static resultUserHandle(result: PasskeyResult): string | undefined {
        return result.userHandle;
    }

    public static resultJson(result: PasskeyResult): string {
        return result.json;
    }
}
