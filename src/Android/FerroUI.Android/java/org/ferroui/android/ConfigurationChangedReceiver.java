package org.ferroui.android;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.database.ContentObserver;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.accessibility.AccessibilityManager;

/**
 * Tells the platform settings that the configuration of the device changed (the night mode, the
 * locale, the density, the font scale and the font weight adjustment), or a setting that is not
 * part of the configuration (the high contrast text, the animator duration scale): the native side
 * reads the values again.
 */
final class ConfigurationChangedReceiver extends BroadcastReceiver {
    /**
     * Registers a receiver of the configuration changes with the application context, and the
     * observers of the high contrast text and the animator duration scale.
     */
    static void register(Context context) {
        IntentFilter filter = new IntentFilter(Intent.ACTION_CONFIGURATION_CHANGED);
        ConfigurationChangedReceiver receiver = new ConfigurationChangedReceiver();
        if (Build.VERSION.SDK_INT >= 33) {
            context.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED);
        } else {
            // The broadcast is one only the system may send.
            context.registerReceiver(receiver, filter);
        }

        registerSettingObservers(context);
    }

    /**
     * Observes the settings that change without a configuration change: the animator duration
     * scale ("remove animations"), and the high contrast text, through its listener from API 36
     * and its secure setting below.
     */
    private static void registerSettingObservers(Context context) {
        ContentObserver observer = new ContentObserver(new Handler(Looper.getMainLooper())) {
            @Override
            public void onChange(boolean selfChange) {
                nativeOnReceive();
            }
        };
        try {
            context.getContentResolver().registerContentObserver(
                    Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE), false, observer);
            if (Build.VERSION.SDK_INT < 36) {
                Uri highContrastText = Settings.Secure.getUriFor(PlatformHelper.HIGH_TEXT_CONTRAST_ENABLED);
                context.getContentResolver().registerContentObserver(highContrastText, false, observer);
            }
        } catch (RuntimeException e) {
            // Without the observers the values are read again on the next configuration change.
        }

        if (Build.VERSION.SDK_INT >= 36) {
            AccessibilityManager manager = context.getSystemService(AccessibilityManager.class);
            if (manager != null) {
                manager.addHighContrastTextStateChangeListener(
                        context.getMainExecutor(),
                        new AccessibilityManager.HighContrastTextStateChangeListener() {
                            @Override
                            public void onHighContrastTextStateChanged(boolean enabled) {
                                nativeOnReceive();
                            }
                        });
            }
        }
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        if (context == null) {
            return;
        }

        nativeOnReceive();
    }

    private static native void nativeOnReceive();
}
