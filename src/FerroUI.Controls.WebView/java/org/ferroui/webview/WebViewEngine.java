package org.ferroui.webview;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.ContextWrapper;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Rect;
import android.net.Uri;
import android.net.http.SslError;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.view.PixelCopy;
import android.view.Surface;
import android.view.View;
import android.view.Window;
import android.webkit.JavascriptInterface;
import android.webkit.SslErrorHandler;
import android.webkit.WebBackForwardList;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.io.ByteArrayOutputStream;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.Executor;
import org.ferroui.android.NativeCallback;

/** The system web view of one web view control; every method runs on the main thread. */
public final class WebViewEngine {
    /** {@code WebViewClient.ERROR_FAILED_SSL_HANDSHAKE}, for a certificate the page failed on. */
    private static final int ERROR_CERTIFICATE = WebViewClient.ERROR_FAILED_SSL_HANDSHAKE;

    // The kinds of call to the owner; the Rust side of this class has the same numbers.
    private static final int NAVIGATION_STARTING = 0;
    private static final int NAVIGATION_COMPLETED = 1;
    private static final int SOURCE_CHANGED = 2;
    private static final int HISTORY_CHANGED = 3;
    private static final int TITLE_CHANGED = 4;
    private static final int WEB_MESSAGE = 5;
    private static final int SCRIPT_COMPLETED = 6;
    private static final int STATUS_TEXT = 7;
    private static final int NEW_WINDOW = 8;
    private static final int SNAPSHOT_COMPLETED = 9;
    // The frame modes (#1754): `FrameHost.FRAME_DRAWN` is 20.
    private static final int EDITING = 21;
    private static final int EDITING_ENDED = 22;

    /** The extra that makes a browser show an address as a Custom Tab, without a session. */
    private static final String CUSTOM_TABS_SESSION = "android.support.customtabs.extra.SESSION";

    private final WebView view;
    /** The parent of the web view in the frame modes, null in the embedded mode. */
    private final FrameHost frames;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final String documentScript;
    private long owner;
    private long nextNavigation = 1;
    private long navigation;
    private boolean isCompleted = true;
    private final Map<Long, byte[]> snapshots = new HashMap<>();

    public WebViewEngine(Context context, long owner, String documentScript) {
        this(context, owner, documentScript, false);
    }

    /**
     * The engine of a control; with {@code frames} the page is drawn into a surface that FerroUI
     * shows in its scene (the frame modes, #1754) instead of on the screen.
     */
    @SuppressLint({"SetJavaScriptEnabled", "AddJavascriptInterface"})
    public WebViewEngine(Context context, long owner, String documentScript, boolean frames) {
        this.owner = owner;
        this.documentScript = documentScript;
        view = new WebView(context);
        WebSettings settings = view.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        // Requests for new windows reach onCreateWindow, which opens none of its own.
        settings.setSupportMultipleWindows(true);
        settings.setJavaScriptCanOpenWindowsAutomatically(true);
        view.addJavascriptInterface(new Host(), "ferrouiWebViewHost");
        view.setWebViewClient(new Client());
        view.setWebChromeClient(new ChromeClient());
        if (frames) {
            view.addJavascriptInterface(new FrameHostInterface(), "ferrouiFrameHost");
            this.frames = new FrameHost(context, view, owner);
        } else {
            this.frames = null;
        }
    }

    /** The native view of the control: the web view, or its frame host in the frame modes. */
    public View view() {
        return frames != null ? frames : view;
    }

    // ---- the frame modes ----------------------------------------------------------------------

    /** The surface the page is drawn into; null draws nothing. */
    public void setFrameSurface(Surface surface) {
        if (frames != null) {
            frames.setSurface(surface);
        }
    }

    public void setFramesActive(boolean active) {
        if (frames != null) {
            frames.setActive(active);
        }
    }

    public void setPageSize(int width, int height) {
        if (frames != null) {
            frames.setPageSize(width, height);
        }
    }

    public boolean framePointer(int kind, int device, float x, float y, int buttons, float wheelX, float wheelY,
            float pressure, int metaState) {
        return frames != null && frames.pointer(kind, device, x, y, buttons, wheelX, wheelY, pressure, metaState);
    }

    public boolean frameKey(boolean down, int keyCode, int metaState) {
        return frames != null && frames.key(down, keyCode, metaState);
    }

    public void frameFocus(boolean focused) {
        if (frames != null) {
            frames.focus(focused);
        }
    }

    /** Forces a fresh frame draw into the active offscreen surface (e.g. after resume or GPU context loss). */
    public void invalidateFrames() {
        if (frames != null) {
            frames.forceInvalidate();
        }
    }

    /** Pauses the Android WebView when the host Activity enters the background. */
    public void onPause() {
        view.onPause();
    }

    /** Resumes the Android WebView when the host Activity returns to the foreground. */
    public void onResume() {
        view.onResume();
        if (frames != null) {
            frames.forceInvalidate();
        }
    }

    /** Announces a navigation the application asked for; false when a handler canceled it. */
    private boolean announce(String uri) {
        long id = nextNavigation++;
        if (owner == 0 || !nativeNavigationStarting(owner, id, uri, false, false)) {
            return false;
        }
        // A handler can close the engine while it is asked.
        if (owner == 0) {
            return false;
        }
        navigation = id;
        isCompleted = false;
        return true;
    }

    public void navigate(String uri) {
        if (announce(uri)) {
            view.loadUrl(uri);
        }
    }

    public void navigateToString(String html) {
        if (announce("about:blank")) {
            view.loadDataWithBaseURL(null, html, "text/html", "UTF-8", null);
        }
    }

    public void reload() {
        String uri = view.getUrl();
        if (announce(uri == null ? "about:blank" : uri)) {
            view.reload();
        }
    }

    public void stop() {
        view.stopLoading();
    }

    private String historyEntry(int offset) {
        WebBackForwardList list = view.copyBackForwardList();
        int index = list.getCurrentIndex() + offset;
        if (index < 0 || index >= list.getSize()) {
            return null;
        }
        return list.getItemAtIndex(index).getUrl();
    }

    public void goBack() {
        String uri = historyEntry(-1);
        if (uri != null && announce(uri)) {
            view.goBack();
        }
    }

    public void goForward() {
        String uri = historyEntry(1);
        if (uri != null && announce(uri)) {
            view.goForward();
        }
    }

    public void executeScript(final long id, String script) {
        view.evaluateJavascript(script, result -> {
            if (owner != 0) {
                nativeScriptCompleted(owner, id, result);
            }
        });
    }

    public void evaluate(String script) {
        view.evaluateJavascript(script, null);
    }

    /**
     * Takes a PNG snapshot of the visible part of the view: copied from the window's surface by
     * PixelCopy where the system has it (Android 8), else drawn into a bitmap. The image is then
     * taken by {@link #takeSnapshot}.
     */
    public void snapshot(final long id) {
        int width = view.getWidth();
        int height = view.getHeight();
        if (width <= 0 || height <= 0) {
            finishSnapshot(id, null, "the web view has no size");
            return;
        }
        final Bitmap bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
        Window window = windowOf(view.getContext());
        // In the frame modes (`frames != null`), `FrameHost` draws nothing onto the Activity's
        // window surface (it renders directly into the offscreen GPU frame surface instead), so
        // PixelCopy on the window would copy whatever FerroUI controls sit behind/above it.
        if (frames == null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && window != null && view.isAttachedToWindow()) {
            int[] location = new int[2];
            view.getLocationInWindow(location);
            Rect area = new Rect(location[0], location[1], location[0] + width, location[1] + height);
            try {
                PixelCopy.request(window, area, bitmap, result -> {
                    if (result == PixelCopy.SUCCESS) {
                        encodeSnapshot(id, bitmap);
                    } else {
                        finishSnapshot(id, null, "PixelCopy failed with " + result);
                    }
                }, main);
                return;
            } catch (IllegalArgumentException error) {
                // The window has no surface yet: drawn below.
            }
        }
        view.draw(new Canvas(bitmap));
        encodeSnapshot(id, bitmap);
    }

    /** The image of a finished snapshot, once. */
    public byte[] takeSnapshot(long id) {
        return snapshots.remove(id);
    }

    private void encodeSnapshot(final long id, final Bitmap bitmap) {
        new Thread(() -> {
            ByteArrayOutputStream stream = new ByteArrayOutputStream();
            boolean isEncoded = bitmap.compress(Bitmap.CompressFormat.PNG, 100, stream);
            bitmap.recycle();
            final byte[] bytes = isEncoded ? stream.toByteArray() : null;
            main.post(() -> finishSnapshot(id, bytes, isEncoded ? null : "the snapshot could not be encoded"));
        }, "ferroui-webview-snapshot").start();
    }

    private void finishSnapshot(long id, byte[] bytes, String error) {
        if (owner == 0) {
            return;
        }
        if (bytes != null) {
            snapshots.put(id, bytes);
        }
        NativeCallback.invoke(owner, SNAPSHOT_COMPLETED, id, 0, bytes != null, false, error, null);
    }

    private static Window windowOf(Context context) {
        while (context instanceof ContextWrapper) {
            if (context instanceof Activity) {
                return ((Activity) context).getWindow();
            }
            context = ((ContextWrapper) context).getBaseContext();
        }
        return null;
    }

    /**
     * Whether the proxy of the web views can be set: {@code androidx.webkit} is in the application
     * and the system web view supports {@code PROXY_OVERRIDE}.
     */
    public static boolean hasProxyOverride() {
        try {
            Class<?> feature = Class.forName("androidx.webkit.WebViewFeature");
            Object isSupported = feature.getMethod("isFeatureSupported", String.class).invoke(null, "PROXY_OVERRIDE");
            return Boolean.TRUE.equals(isSupported);
        } catch (ReflectiveOperationException | RuntimeException | LinkageError error) {
            return false;
        }
    }

    /**
     * Sets the proxy of every web view of the process ({@code ProxyController} of
     * {@code androidx.webkit}, reached by reflection so that the class has no dependency on it).
     * Returns false where it is not available.
     */
    public static boolean setProxy(String rule, String[] bypassRules) {
        if (!hasProxyOverride()) {
            return false;
        }
        try {
            Class<?> builderClass = Class.forName("androidx.webkit.ProxyConfig$Builder");
            Object builder = builderClass.getConstructor().newInstance();
            builderClass.getMethod("addProxyRule", String.class).invoke(builder, rule);
            for (String bypass : bypassRules) {
                builderClass.getMethod("addBypassRule", String.class).invoke(builder, bypass);
            }
            Object config = builderClass.getMethod("build").invoke(builder);
            Class<?> configClass = Class.forName("androidx.webkit.ProxyConfig");
            Class<?> controllerClass = Class.forName("androidx.webkit.ProxyController");
            Object controller = controllerClass.getMethod("getInstance").invoke(null);
            Executor direct = Runnable::run;
            Runnable done = () -> { };
            controllerClass
                    .getMethod("setProxyOverride", configClass, Executor.class, Runnable.class)
                    .invoke(controller, config, direct, done);
            return true;
        } catch (ReflectiveOperationException | RuntimeException | LinkageError error) {
            return false;
        }
    }

    /**
     * Opens an address in a Custom Tab of the default browser (the session extra without a
     * session, so no library is needed). The sign-in comes back as an activation of the
     * application at its callback address.
     */
    public static boolean openCustomTab(Context context, String uri) {
        Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(uri));
        Bundle extras = new Bundle();
        extras.putBinder(CUSTOM_TABS_SESSION, null);
        intent.putExtras(extras);
        if (!(context instanceof Activity)) {
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        }
        try {
            context.startActivity(intent);
            return true;
        } catch (ActivityNotFoundException | SecurityException error) {
            return false;
        }
    }

    /** After this no callback reaches the owner. */
    public void close() {
        owner = 0;
        snapshots.clear();
        main.removeCallbacksAndMessages(null);
        view.stopLoading();
        view.setWebViewClient(new WebViewClient());
        view.setWebChromeClient(null);
        view.removeJavascriptInterface("ferrouiWebViewHost");
        if (frames != null) {
            view.removeJavascriptInterface("ferrouiFrameHost");
            frames.setActive(false);
            frames.setSurface(null);
            frames.removeView(view);
        }
        view.destroy();
    }

    private void complete(boolean isSuccess, int error) {
        if (isCompleted || owner == 0) {
            return;
        }
        isCompleted = true;
        nativeNavigationCompleted(owner, navigation, isSuccess, error);
    }

    private void reportHistory() {
        if (owner != 0) {
            nativeHistoryChanged(owner, view.canGoBack(), view.canGoForward());
        }
    }

    /** Where the caret of the focused editable element is, in the frame modes. */
    private final class FrameHostInterface {
        @JavascriptInterface
        public void editing(final float x, final float y, final float width, final float height) {
            // Called on a thread of the web view.
            main.post(() -> {
                if (owner != 0) {
                    String rect = x + "," + y + "," + width + "," + height;
                    NativeCallback.invoke(owner, EDITING, 0, 0, false, false, rect, null);
                }
            });
        }

        @JavascriptInterface
        public void editingEnded() {
            main.post(() -> {
                if (owner != 0) {
                    NativeCallback.invoke(owner, EDITING_ENDED, 0, 0, false, false, null, null);
                }
            });
        }
    }

    private final class Host {
        @JavascriptInterface
        public void status(final String text) {
            // Called on a thread of the web view.
            main.post(() -> {
                if (owner != 0) {
                    NativeCallback.invoke(owner, STATUS_TEXT, 0, 0, false, false, text == null ? "" : text, null);
                }
            });
        }

        @JavascriptInterface
        public void postMessage(final String json) {
            // Called on a thread of the web view.
            main.post(() -> {
                if (owner != 0) {
                    String source = view.getUrl();
                    nativeWebMessage(owner, source == null ? "" : source, json);
                }
            });
        }
    }

    private final class Client extends WebViewClient {
        @Override
        public boolean shouldOverrideUrlLoading(WebView webView, WebResourceRequest request) {
            if (owner == 0 || !request.isForMainFrame()) {
                return false;
            }
            boolean isRedirected = request.isRedirect();
            long id = isRedirected ? navigation : nextNavigation++;
            boolean allow = nativeNavigationStarting(
                    owner, id, request.getUrl().toString(), request.hasGesture(), isRedirected);
            if (allow && owner != 0) {
                navigation = id;
                isCompleted = false;
            }
            return !allow;
        }

        @Override
        public void onPageStarted(WebView webView, String url, Bitmap favicon) {
            webView.evaluateJavascript(documentScript, null);
            if (owner != 0 && url != null) {
                nativeSourceChanged(owner, url);
            }
        }

        @Override
        public void doUpdateVisitedHistory(WebView webView, String url, boolean isReload) {
            if (owner != 0 && url != null) {
                nativeSourceChanged(owner, url);
            }
            reportHistory();
        }

        @Override
        public void onPageFinished(WebView webView, String url) {
            reportHistory();
            complete(true, 0);
        }

        @Override
        public void onReceivedError(WebView webView, WebResourceRequest request, WebResourceError error) {
            if (request.isForMainFrame()) {
                complete(false, error.getErrorCode());
            }
        }

        @Override
        public void onReceivedSslError(WebView webView, SslErrorHandler handler, SslError error) {
            handler.cancel();
            complete(false, ERROR_CERTIFICATE);
        }
    }

    private final class ChromeClient extends WebChromeClient {
        /**
         * A request for a new window: its address is read by a web view that loads nothing, and
         * reported; no window is opened (the control decides).
         */
        @Override
        public boolean onCreateWindow(WebView webView, boolean isDialog, final boolean isUserGesture, Message result) {
            final WebView reader = new WebView(webView.getContext());
            reader.setWebViewClient(new WebViewClient() {
                private boolean isReported;

                private boolean report(String uri) {
                    if (!isReported) {
                        isReported = true;
                        main.post(() -> {
                            if (owner != 0 && uri != null) {
                                NativeCallback.invoke(owner, NEW_WINDOW, 0, 0, isUserGesture, false, uri, null);
                            }
                            reader.destroy();
                        });
                    }
                    return true;
                }

                @Override
                public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                    return report(request.getUrl().toString());
                }

                @Override
                public void onPageStarted(WebView view, String url, Bitmap favicon) {
                    view.stopLoading();
                    report(url);
                }
            });
            WebView.WebViewTransport transport = (WebView.WebViewTransport) result.obj;
            transport.setWebView(reader);
            result.sendToTarget();
            return true;
        }

        @Override
        public void onReceivedTitle(WebView webView, String title) {
            if (owner != 0) {
                nativeTitleChanged(owner, title == null ? "" : title);
            }
        }
    }

    private static boolean nativeNavigationStarting(
            long owner, long id, String uri, boolean isUserInitiated, boolean isRedirected) {
        return NativeCallback.invoke(owner, NAVIGATION_STARTING, id, 0, isUserInitiated, isRedirected, uri, null);
    }

    private static void nativeNavigationCompleted(long owner, long id, boolean isSuccess, int error) {
        NativeCallback.invoke(owner, NAVIGATION_COMPLETED, id, error, isSuccess, false, null, null);
    }

    private static void nativeSourceChanged(long owner, String uri) {
        NativeCallback.invoke(owner, SOURCE_CHANGED, 0, 0, false, false, uri, null);
    }

    private static void nativeHistoryChanged(long owner, boolean canGoBack, boolean canGoForward) {
        NativeCallback.invoke(owner, HISTORY_CHANGED, 0, 0, canGoBack, canGoForward, null, null);
    }

    private static void nativeTitleChanged(long owner, String title) {
        NativeCallback.invoke(owner, TITLE_CHANGED, 0, 0, false, false, title, null);
    }

    private static void nativeWebMessage(long owner, String source, String json) {
        NativeCallback.invoke(owner, WEB_MESSAGE, 0, 0, false, false, source, json);
    }

    private static void nativeScriptCompleted(long owner, long id, String result) {
        NativeCallback.invoke(owner, SCRIPT_COMPLETED, id, 0, false, false, result, null);
    }
}
