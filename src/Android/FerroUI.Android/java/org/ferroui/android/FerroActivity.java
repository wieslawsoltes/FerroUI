package org.ferroui.android;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.KeyboardShortcutGroup;
import android.view.KeyboardShortcutInfo;
import android.view.Menu;
import android.view.View;
import android.view.WindowManager;
import android.window.BackEvent;
import android.window.OnBackAnimationCallback;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

import java.util.List;

/**
 * An activity that shows a view of the framework. The main activity of an application derives from
 * {@link FerroMainActivity}.
 *
 * The class forwards the lifecycle, the intents, the results and the back button to the native
 * side, which holds the logic.
 */
public class FerroActivity extends Activity {
    private long nativeHandle;
    private OnBackInvokedCallback backCallback;

    /** Whether this is the main activity of the application. */
    protected boolean isMainActivity() {
        return false;
    }

    private static Uri data(Intent intent) {
        return intent != null ? intent.getData() : null;
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        // The view is created before the activity is: the content view is set first.
        nativeHandle = nativeOnCreate(isMainActivity());
        super.onCreate(savedInstanceState);
        nativeOnCreated(nativeHandle);
        nativeHandleIntent(nativeHandle, data(getIntent()));
        ShortcutHelper.received(getIntent());
        // A notification of the application that started it (#1867).
        NotificationHelper.handleIntent(this, getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);

        nativeHandleIntent(nativeHandle, data(intent));
        ShortcutHelper.received(intent);
        // A notification of the application that was tapped while it runs (#1867).
        NotificationHelper.handleIntent(this, intent);
    }

    @Override
    protected void onStart() {
        nativeOnStart(nativeHandle);
        super.onStart();
    }

    @Override
    protected void onStop() {
        nativeOnStop(nativeHandle);
        super.onStop();
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (nativeHandle != 0) {
            nativeOnTrimMemory(nativeHandle, level);
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onLowMemory() {
        super.onLowMemory();
        if (nativeHandle != 0) {
            nativeOnLowMemory(nativeHandle);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();

        // Android only respects the cutout mode if it has been set once before the window becomes
        // visible.
        if (Build.VERSION.SDK_INT >= 28 && getWindow() != null) {
            getWindow().getAttributes().layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        }

        nativeOnResume(nativeHandle);
    }

    @Override
    protected void onDestroy() {
        nativeOnDestroy(nativeHandle);
        nativeHandle = 0;
        super.onDestroy();
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);

        // The Sharesheet of a share of the framework closed (#1847).
        if (FerroShare.onActivityResult(requestCode)) {
            return;
        }

        nativeOnActivityResult(nativeHandle, requestCode, resultCode, data);
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);

        nativeOnRequestPermissionsResult(nativeHandle, requestCode, permissions, grantResults);
    }

    // ---- the keyboard shortcuts helper ---------------------------------------------------------

    /**
     * The shortcuts helper of the system (Meta+/) lists the hot keys of the framework view of the
     * activity in a group of its own (#1860): lines of the key code, the meta state and the label.
     */
    @Override
    public void onProvideKeyboardShortcuts(List<KeyboardShortcutGroup> data, Menu menu, int deviceId) {
        super.onProvideKeyboardShortcuts(data, menu, deviceId);
        String[] shortcuts = nativeHandle != 0 ? nativeGetKeyboardShortcuts(nativeHandle) : null;
        if (shortcuts == null || shortcuts.length == 0) {
            return;
        }
        CharSequence title = getTitle();
        KeyboardShortcutGroup group = new KeyboardShortcutGroup(title != null ? title : "");
        for (String line : shortcuts) {
            String[] parts = line.split("\t", 3);
            if (parts.length < 3) {
                continue;
            }
            try {
                int keyCode = Integer.parseInt(parts[0]);
                int modifiers = Integer.parseInt(parts[1]);
                group.addItem(new KeyboardShortcutInfo(parts[2], keyCode, modifiers));
            } catch (NumberFormatException e) {
                // A line the native side did not write: left out.
            }
        }
        data.add(group);
    }

    // ---- the back button ----------------------------------------------------------------------

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (Build.VERSION.SDK_INT >= 33) {
            // A system that does not call the back callback of the window (an application that
            // opted out of it) calls this: the callback handles it.
            handleOnBackPressed();
            return;
        }

        if (!nativeOnBackPressed(nativeHandle)) {
            super.onBackPressed();
        }
    }

    /** No back callback: the system takes the back (back to home, the previous activity). */
    private static final int BACK_CALLBACK_NONE = 0;
    /** A back callback that takes the completed back only (API 33). */
    private static final int BACK_CALLBACK_INVOKED = 1;
    /** A back callback that also follows the predictive back gesture (API 34). */
    private static final int BACK_CALLBACK_ANIMATED = 2;

    /**
     * Registers the back callback of the kind the native side decided with the window of the
     * activity, in place of the one it has (API 33): none while the application takes no back,
     * so the system shows its own back to home.
     */
    void setBackCallback(int kind) {
        if (Build.VERSION.SDK_INT < 33) {
            return;
        }
        if (backCallback != null) {
            getOnBackInvokedDispatcher().unregisterOnBackInvokedCallback(backCallback);
            backCallback = null;
        }
        if (kind == BACK_CALLBACK_ANIMATED && Build.VERSION.SDK_INT >= 34) {
            backCallback = new AnimatedBackCallback();
        } else if (kind != BACK_CALLBACK_NONE) {
            backCallback = this::handleOnBackPressed;
        }
        if (backCallback != null) {
            getOnBackInvokedDispatcher()
                    .registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, backCallback);
        }
    }

    /**
     * The back callback that follows the predictive back gesture (API 34): the start, the progress
     * and the cancellation go to the native side with the touch in device-independent pixels of
     * the window; the completion is the back request.
     */
    private final class AnimatedBackCallback implements OnBackAnimationCallback {
        @Override
        public void onBackStarted(BackEvent event) {
            sendBackEvent(event, true);
        }

        @Override
        public void onBackProgressed(BackEvent event) {
            sendBackEvent(event, false);
        }

        @Override
        public void onBackInvoked() {
            handleOnBackPressed();
        }

        @Override
        public void onBackCancelled() {
            nativeOnBackCancelled(nativeHandle);
        }
    }

    private void sendBackEvent(BackEvent event, boolean started) {
        float x = event.getTouchX();
        float y = event.getTouchY();
        View decor = getWindow() != null ? getWindow().getDecorView() : null;
        float density = getResources().getDisplayMetrics().density;
        if (decor != null && !Float.isNaN(x) && !Float.isNaN(y)) {
            int[] location = new int[2];
            decor.getLocationOnScreen(location);
            x -= location[0];
            y -= location[1];
        }
        if (density > 0) {
            x /= density;
            y /= density;
        }
        if (started) {
            nativeOnBackStarted(nativeHandle, event.getProgress(), x, y, event.getSwipeEdge());
        } else {
            nativeOnBackProgressed(nativeHandle, event.getProgress(), x, y, event.getSwipeEdge());
        }
    }

    /**
     * The back callback: the native side raises the back request, and answers whether nobody
     * handled it, in which case the activity does what the system does by default.
     */
    @SuppressWarnings("deprecation")
    private void handleOnBackPressed() {
        if (nativeHandleOnBackPressed(nativeHandle)) {
            super.onBackPressed();
        }
    }

    private native long nativeOnCreate(boolean isMainActivity);

    private static native void nativeOnCreated(long handle);

    private static native void nativeHandleIntent(long handle, Uri data);

    private static native void nativeOnStart(long handle);

    private static native void nativeOnStop(long handle);

    private static native void nativeOnTrimMemory(long handle, int level);

    private static native void nativeOnLowMemory(long handle);

    private static native void nativeOnResume(long handle);

    private static native void nativeOnDestroy(long handle);

    private static native void nativeOnActivityResult(long handle, int requestCode, int resultCode, Intent data);

    private static native void nativeOnRequestPermissionsResult(
            long handle, int requestCode, String[] permissions, int[] grantResults);

    private static native boolean nativeOnBackPressed(long handle);

    private static native boolean nativeHandleOnBackPressed(long handle);

    private static native String[] nativeGetKeyboardShortcuts(long handle);

    private static native void nativeOnBackStarted(long handle, float progress, float x, float y, int edge);

    private static native void nativeOnBackProgressed(long handle, float progress, float x, float y, int edge);

    private static native void nativeOnBackCancelled(long handle);
}
