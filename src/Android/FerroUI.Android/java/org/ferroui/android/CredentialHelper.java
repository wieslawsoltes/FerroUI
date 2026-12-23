package org.ferroui.android;

import android.app.Activity;
import android.content.Context;
import android.credentials.CreateCredentialException;
import android.credentials.CreateCredentialRequest;
import android.credentials.CreateCredentialResponse;
import android.credentials.Credential;
import android.credentials.CredentialManager;
import android.credentials.CredentialOption;
import android.credentials.GetCredentialException;
import android.credentials.GetCredentialRequest;
import android.credentials.GetCredentialResponse;
import android.os.Build;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.OutcomeReceiver;

import org.json.JSONObject;

import java.util.concurrent.Executor;

/**
 * Passkeys through the credential manager of the system ({@code android.credentials}, API 34), for
 * platform/android_credentials.rs. The requests carry the WebAuthn JSON as it is, in the bundles
 * the credential providers read (the keys and values of the public key credential types of the
 * Jetpack library, which the providers of the system understand), so no library is needed.
 *
 * Every outcome is delivered on the main thread through {@link NativeCallback#invoke} with the
 * number of the native callback: {@link #KIND_REGISTRATION} and {@link #KIND_ASSERTION} with the
 * response JSON and the credential id (and, for an assertion, the user handle after a space), or
 * {@link #KIND_ERROR} with the type and the message of the exception. No method throws.
 *
 * Only called on API 34 and later (the native side checks the version first).
 */
final class CredentialHelper {
    private CredentialHelper() { }

    static final int KIND_REGISTRATION = 1;
    static final int KIND_ASSERTION = 2;
    static final int KIND_ERROR = 3;

    private static final String TYPE_PUBLIC_KEY_CREDENTIAL = "androidx.credentials.TYPE_PUBLIC_KEY_CREDENTIAL";
    private static final String KEY_SUBTYPE = "androidx.credentials.BUNDLE_KEY_SUBTYPE";
    private static final String SUBTYPE_CREATE =
            "androidx.credentials.BUNDLE_VALUE_SUBTYPE_CREATE_PUBLIC_KEY_CREDENTIAL_REQUEST";
    private static final String SUBTYPE_GET =
            "androidx.credentials.BUNDLE_VALUE_SUBTYPE_GET_PUBLIC_KEY_CREDENTIAL_OPTION";
    private static final String KEY_REQUEST_JSON = "androidx.credentials.BUNDLE_KEY_REQUEST_JSON";
    private static final String KEY_PREFER_IMMEDIATELY_AVAILABLE =
            "androidx.credentials.BUNDLE_KEY_PREFER_IMMEDIATELY_AVAILABLE_CREDENTIALS";
    private static final String KEY_DISPLAY_INFO = "androidx.credentials.BUNDLE_KEY_REQUEST_DISPLAY_INFO";
    private static final String KEY_USER_ID = "androidx.credentials.BUNDLE_KEY_USER_ID";
    private static final String KEY_USER_DISPLAY_NAME = "androidx.credentials.BUNDLE_KEY_USER_DISPLAY_NAME";
    private static final String KEY_IS_AUTO_SELECT_ALLOWED = "androidx.credentials.BUNDLE_KEY_IS_AUTO_SELECT_ALLOWED";
    private static final String KEY_TYPE_PRIORITY = "androidx.credentials.BUNDLE_KEY_TYPE_PRIORITY_VALUE";
    /** {@code CredentialOption.PRIORITY_PASSKEY_OR_SIMILAR} of the Jetpack library. */
    private static final int PRIORITY_PASSKEY = 100;
    private static final String KEY_REGISTRATION_RESPONSE_JSON =
            "androidx.credentials.BUNDLE_KEY_REGISTRATION_RESPONSE_JSON";
    private static final String KEY_AUTHENTICATION_RESPONSE_JSON =
            "androidx.credentials.BUNDLE_KEY_AUTHENTICATION_RESPONSE_JSON";

    private static final String UNKNOWN_CREATE = "android.credentials.CreateCredentialException.TYPE_UNKNOWN";
    private static final String UNKNOWN_GET = "android.credentials.GetCredentialException.TYPE_UNKNOWN";
    private static final String NO_CREDENTIAL = "android.credentials.GetCredentialException.TYPE_NO_CREDENTIAL";

    /** Whether the system has the credential manager. */
    static boolean isSupported(Context context) {
        if (Build.VERSION.SDK_INT < 34) {
            return false;
        }
        try {
            return context.getSystemService(CredentialManager.class) != null;
        } catch (Throwable e) {
            return false;
        }
    }

    /**
     * Starts the creation of a passkey with the WebAuthn creation options {@code requestJson}; the
     * outcome goes to the callback. The signal cancels the request.
     */
    static CancellationSignal createPasskey(Activity activity, String requestJson, long callback) {
        CancellationSignal signal = new CancellationSignal();
        Executor executor = activity.getMainExecutor();
        try {
            CredentialManager manager = activity.getSystemService(CredentialManager.class);
            Bundle data = new Bundle();
            data.putString(KEY_SUBTYPE, SUBTYPE_CREATE);
            data.putString(KEY_REQUEST_JSON, requestJson);
            data.putBoolean(KEY_PREFER_IMMEDIATELY_AVAILABLE, false);
            Bundle candidateQueryData = new Bundle(data);
            Bundle displayInfo = displayInfo(requestJson);
            if (displayInfo != null) {
                data.putBundle(KEY_DISPLAY_INFO, displayInfo);
            }
            CreateCredentialRequest request =
                    new CreateCredentialRequest.Builder(TYPE_PUBLIC_KEY_CREDENTIAL, data, candidateQueryData)
                            .setIsSystemProviderRequired(false)
                            .setAlwaysSendAppInfoToProvider(true)
                            .build();
            manager.createCredential(activity, request, signal, executor,
                    new OutcomeReceiver<CreateCredentialResponse, CreateCredentialException>() {
                        @Override
                        public void onResult(CreateCredentialResponse response) {
                            String json = response.getData().getString(KEY_REGISTRATION_RESPONSE_JSON);
                            String id = json == null ? null : credentialId(json);
                            if (id == null) {
                                deliver(callback, KIND_ERROR, UNKNOWN_CREATE, "the provider returned no registration");
                            } else {
                                deliver(callback, KIND_REGISTRATION, json, id);
                            }
                        }

                        @Override
                        public void onError(CreateCredentialException error) {
                            deliver(callback, KIND_ERROR, error.getType(), String.valueOf(error.getMessage()));
                        }
                    });
        } catch (Throwable e) {
            failLater(executor, callback, e);
        }
        return signal;
    }

    /**
     * Starts a sign-in with a passkey with the WebAuthn request options {@code requestJson}; the
     * outcome goes to the callback. The signal cancels the request.
     */
    static CancellationSignal getPasskey(Activity activity, String requestJson, long callback) {
        CancellationSignal signal = new CancellationSignal();
        Executor executor = activity.getMainExecutor();
        try {
            CredentialManager manager = activity.getSystemService(CredentialManager.class);
            Bundle requestData = new Bundle();
            requestData.putString(KEY_SUBTYPE, SUBTYPE_GET);
            requestData.putString(KEY_REQUEST_JSON, requestJson);
            requestData.putBoolean(KEY_IS_AUTO_SELECT_ALLOWED, false);
            requestData.putInt(KEY_TYPE_PRIORITY, PRIORITY_PASSKEY);
            Bundle candidateQueryData = new Bundle(requestData);
            CredentialOption option =
                    new CredentialOption.Builder(TYPE_PUBLIC_KEY_CREDENTIAL, requestData, candidateQueryData)
                            .setIsSystemProviderRequired(false)
                            .build();
            GetCredentialRequest request = new GetCredentialRequest.Builder(new Bundle())
                    .addCredentialOption(option)
                    .build();
            manager.getCredential(activity, request, signal, executor,
                    new OutcomeReceiver<GetCredentialResponse, GetCredentialException>() {
                        @Override
                        public void onResult(GetCredentialResponse response) {
                            Credential credential = response.getCredential();
                            if (!TYPE_PUBLIC_KEY_CREDENTIAL.equals(credential.getType())) {
                                deliver(callback, KIND_ERROR, NO_CREDENTIAL, "the provider returned no passkey");
                                return;
                            }
                            String json = credential.getData().getString(KEY_AUTHENTICATION_RESPONSE_JSON);
                            String id = json == null ? null : credentialId(json);
                            if (id == null) {
                                deliver(callback, KIND_ERROR, UNKNOWN_GET, "the provider returned no assertion");
                                return;
                            }
                            String userHandle = userHandle(json);
                            deliver(callback, KIND_ASSERTION, json, userHandle == null ? id : id + " " + userHandle);
                        }

                        @Override
                        public void onError(GetCredentialException error) {
                            deliver(callback, KIND_ERROR, error.getType(), String.valueOf(error.getMessage()));
                        }
                    });
        } catch (Throwable e) {
            failLater(executor, callback, e);
        }
        return signal;
    }

    /** What the account chooser of the system shows for a new passkey: the user of the options. */
    private static Bundle displayInfo(String requestJson) {
        try {
            JSONObject user = new JSONObject(requestJson).getJSONObject("user");
            String name = user.optString("name", "");
            if (name.isEmpty()) {
                return null;
            }
            Bundle bundle = new Bundle();
            bundle.putCharSequence(KEY_USER_ID, name);
            String displayName = user.optString("displayName", "");
            if (!displayName.isEmpty()) {
                bundle.putCharSequence(KEY_USER_DISPLAY_NAME, displayName);
            }
            return bundle;
        } catch (Throwable e) {
            // The provider reads the user from the JSON itself.
            return null;
        }
    }

    /** The {@code id} of a response, or null. */
    private static String credentialId(String responseJson) {
        try {
            String id = new JSONObject(responseJson).optString("id", "");
            return id.isEmpty() ? null : id;
        } catch (Throwable e) {
            return null;
        }
    }

    /** The {@code response.userHandle} of an assertion, or null. */
    private static String userHandle(String responseJson) {
        try {
            JSONObject response = new JSONObject(responseJson).optJSONObject("response");
            if (response == null || response.isNull("userHandle")) {
                return null;
            }
            String handle = response.optString("userHandle", "");
            return handle.isEmpty() ? null : handle;
        } catch (Throwable e) {
            return null;
        }
    }

    /** Delivers a request that could not be made, after the native call that started it returned. */
    private static void failLater(Executor executor, long callback, Throwable exception) {
        String type = exception.getClass().getName();
        String message = String.valueOf(exception.getMessage());
        executor.execute(() -> deliver(callback, KIND_ERROR, type, message));
    }

    private static void deliver(long callback, int kind, String first, String second) {
        NativeCallback.invoke(callback, kind, 0, 0, false, false, first, second);
    }
}
