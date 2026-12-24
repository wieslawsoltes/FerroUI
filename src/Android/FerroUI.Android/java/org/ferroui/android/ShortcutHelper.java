package org.ferroui.android;

import android.content.Context;
import android.content.Intent;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import java.util.ArrayList;
import java.util.List;

/**
 * The jump list of the application (#1276): its items as the dynamic shortcuts of the launcher,
 * through the shortcut manager of the system. A shortcut starts the launch activity of the
 * application with the item's arguments in the extra {@link #EXTRA_ARGUMENTS}; the activity
 * passes every intent it is given to {@link #received}, which reports the arguments to the native
 * side once the application registered the jump list, and keeps them until then.
 *
 * The methods are called on the UI thread only; a method that fails answers false.
 */
final class ShortcutHelper {
    private ShortcutHelper() { }

    /** The extra of the launch intent with the arguments of the chosen shortcut. */
    static final String EXTRA_ARGUMENTS = "org.ferroui.android.shortcut.arguments";

    /** Whether the native side reports the chosen shortcuts (the application registered it). */
    private static boolean enabled;

    /** The arguments of a shortcut chosen before the native side reported them. */
    private static String pending;

    private static ShortcutManager manager(Context context) {
        return context.getSystemService(ShortcutManager.class);
    }

    /** Whether the launcher shows the dynamic shortcuts of the application. */
    static boolean isSupported(Context context) {
        return manager(context) != null;
    }

    /** The most shortcuts the launcher shows. */
    static int maxShortcuts(Context context) {
        ShortcutManager manager = manager(context);
        return manager != null ? manager.getMaxShortcutCountPerActivity() : 0;
    }

    /**
     * Replaces the dynamic shortcuts of the application: one for each element of the arrays,
     * with its arguments, its short label (the display name) and its long label (the
     * description, or the display name), ranked in their order.
     */
    static boolean setShortcuts(Context context, String[] arguments, String[] labels, String[] longLabels) {
        try {
            ShortcutManager manager = manager(context);
            if (manager == null) {
                return false;
            }
            Intent launch = context.getPackageManager().getLaunchIntentForPackage(context.getPackageName());
            List<ShortcutInfo> shortcuts = new ArrayList<>();
            int count = Math.min(arguments.length, manager.getMaxShortcutCountPerActivity());
            for (int index = 0; index < count; index++) {
                Intent intent = launch != null ? new Intent(launch) : new Intent();
                intent.setAction(Intent.ACTION_VIEW);
                intent.putExtra(EXTRA_ARGUMENTS, arguments[index]);
                intent.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
                shortcuts.add(new ShortcutInfo.Builder(context, "org.ferroui.jumplist." + index)
                    .setShortLabel(labels[index])
                    .setLongLabel(longLabels[index])
                    .setRank(index)
                    .setIntent(intent)
                    .build());
            }
            return manager.setDynamicShortcuts(shortcuts);
        } catch (RuntimeException exception) {
            return false;
        }
    }

    /** Called by the activity with each intent it is given. */
    static void received(Intent intent) {
        String arguments = intent != null ? intent.getStringExtra(EXTRA_ARGUMENTS) : null;
        if (arguments == null) {
            return;
        }
        // An intent the activity is given again (a recreated activity) is not reported again.
        intent.removeExtra(EXTRA_ARGUMENTS);
        if (enabled) {
            nativeInvoked(arguments);
        } else {
            pending = arguments;
        }
    }

    /**
     * Called by the native side when the application registers the jump list: the chosen
     * shortcuts are reported from then on. Answers the arguments of a shortcut chosen before, or
     * null.
     */
    static String enable() {
        enabled = true;
        String arguments = pending;
        pending = null;
        return arguments;
    }

    private static native void nativeInvoked(String arguments);
}
