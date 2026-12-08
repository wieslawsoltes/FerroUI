package org.ferroui.android;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.RemoteInput;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.service.notification.StatusBarNotification;

import java.io.InputStream;

/**
 * The notifications of the system for {@code AppNotificationManager} (#1867): channels, the
 * notification built with the platform's {@link Notification.Builder}, buttons with
 * {@link RemoteInput} text boxes, and a {@link PendingIntent} back to the main activity with the
 * arguments of what was activated. An activation goes to the native side through
 * {@link NativeCallback#invoke} (kind {@link #RESULT_ACTIVATED}, the encoded arguments and the
 * text boxes as texts); one that starts the application waits in {@link #takeLaunchActivation}.
 */
final class FerroNotifications {
    private FerroNotifications() { }

    static final int RESULT_ACTIVATED = 1;

    private static final String EXTRA_ARGUMENT = "org.ferroui.notification.ARGUMENT";
    private static final String EXTRA_ID = "org.ferroui.notification.ID";
    private static final String EXTRA_TAG = "org.ferroui.notification.TAG";
    private static final String EXTRA_GROUP = "org.ferroui.notification.GROUP";
    private static final String EXTRA_INPUT_IDS = "org.ferroui.notification.INPUT_IDS";
    private static final String EXTRA_BUTTON = "org.ferroui.notification.BUTTON";

    private static final String CHANNEL_DEFAULT = "ferroui.default";
    private static final String CHANNEL_HIGH = "ferroui.high";
    private static final String CHANNEL_SILENT = "ferroui.silent";

    // The flags of a notification, as the native side sets them (`android_notifications.rs`).
    static final int FLAG_HIGH = 1;
    static final int FLAG_SILENT = 2;
    static final int FLAG_SUPPRESS_DISPLAY = 4;
    static final int FLAG_SHOW_WHEN = 8;

    // The kinds of a removal.
    static final int REMOVE_ID = 0;
    static final int REMOVE_TAG = 1;
    static final int REMOVE_TAG_AND_GROUP = 2;
    static final int REMOVE_GROUP = 3;
    static final int REMOVE_ALL = 4;

    // What `setting` answers.
    static final int SETTING_ENABLED = 0;
    static final int SETTING_DISABLED_FOR_APPLICATION = 1;
    static final int SETTING_NOT_DETERMINED = 2;

    /** Separates the parts of an encoded list of text boxes. */
    private static final char UNIT = '\u001f';
    private static final char RECORD = '\u001e';

    private static final String PREFERENCES = "org.ferroui.notifications";
    private static final String PREFERENCE_ASKED = "permission_asked";

    /** The callback of the native side, 0 while nothing is registered. */
    private static long callback;
    /** The activation that started the application, until the native side takes it. */
    private static String[] launchActivation;

    static void setCallback(long handle) {
        callback = handle;
    }

    /** The activation that started the application (the arguments, the text boxes), once. */
    static String[] takeLaunchActivation() {
        String[] activation = launchActivation;
        launchActivation = null;
        return activation;
    }

    /**
     * Reads an activation from the intent of the activity: a notification or one of its buttons
     * was tapped. The arguments are removed from the intent so that a recreated activity does
     * not deliver them twice.
     */
    static boolean handleIntent(Activity activity, Intent intent) {
        if (intent == null || !intent.hasExtra(EXTRA_ARGUMENT)) {
            return false;
        }
        String argument = intent.getStringExtra(EXTRA_ARGUMENT);
        StringBuilder inputs = new StringBuilder();
        Bundle results = RemoteInput.getResultsFromIntent(intent);
        String[] inputIds = intent.getStringArrayExtra(EXTRA_INPUT_IDS);
        if (results != null && inputIds != null) {
            for (String id : inputIds) {
                CharSequence text = results.getCharSequence(id);
                if (text != null) {
                    inputs.append(id).append(UNIT).append(text).append(RECORD);
                }
            }
        }
        if (intent.getBooleanExtra(EXTRA_BUTTON, false)) {
            // A button does not close its notification by itself.
            NotificationManager manager = activity.getSystemService(NotificationManager.class);
            if (manager != null) {
                manager.cancel(intent.getStringExtra(EXTRA_TAG), intent.getIntExtra(EXTRA_ID, 0));
            }
        }
        intent.removeExtra(EXTRA_ARGUMENT);
        String[] activation = { argument != null ? argument : "", inputs.toString() };
        if (callback != 0) {
            NativeCallback.invoke(callback, RESULT_ACTIVATED, 0, 0, false, false, activation[0], activation[1]);
        } else {
            launchActivation = activation;
        }
        return true;
    }

    /** Creates the channels of the application (API 26); creating them again changes nothing. */
    static void ensureChannels(Context context) {
        if (Build.VERSION.SDK_INT < 26) {
            return;
        }
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null) {
            return;
        }
        manager.createNotificationChannel(new NotificationChannel(
                CHANNEL_DEFAULT, "Notifications", NotificationManager.IMPORTANCE_DEFAULT));
        manager.createNotificationChannel(new NotificationChannel(
                CHANNEL_HIGH, "Important notifications", NotificationManager.IMPORTANCE_HIGH));
        manager.createNotificationChannel(new NotificationChannel(
                CHANNEL_SILENT, "Silent notifications", NotificationManager.IMPORTANCE_LOW));
    }

    /** Removes the channels and with them the notifications and the settings of the user. */
    static void deleteChannels(Context context) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null) {
            return;
        }
        manager.cancelAll();
        if (Build.VERSION.SDK_INT >= 26) {
            manager.deleteNotificationChannel(CHANNEL_DEFAULT);
            manager.deleteNotificationChannel(CHANNEL_HIGH);
            manager.deleteNotificationChannel(CHANNEL_SILENT);
        }
    }

    /** Whether the application may show notifications now; the user was asked before, or not. */
    static int setting(Context context) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager != null && manager.areNotificationsEnabled()) {
            return SETTING_ENABLED;
        }
        if (Build.VERSION.SDK_INT >= 33
                && context.checkSelfPermission("android.permission.POST_NOTIFICATIONS")
                        != PackageManager.PERMISSION_GRANTED
                && !context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
                        .getBoolean(PREFERENCE_ASKED, false)) {
            return SETTING_NOT_DETERMINED;
        }
        return SETTING_DISABLED_FOR_APPLICATION;
    }

    /** Remembers that the permission was asked for, which tells a refusal from a question to ask. */
    static void markPermissionAsked(Context context) {
        SharedPreferences preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE);
        preferences.edit().putBoolean(PREFERENCE_ASKED, true).apply();
    }

    static boolean areEnabled(Context context) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        return manager != null && manager.areNotificationsEnabled();
    }

    /** A bitmap of a {@code file:} or {@code content:} URI; null for another or a failure. */
    private static Bitmap bitmap(Context context, String uri) {
        if (uri == null) {
            return null;
        }
        Uri parsed = Uri.parse(uri);
        if (!"file".equals(parsed.getScheme()) && !"content".equals(parsed.getScheme())) {
            return null;
        }
        try (InputStream stream = context.getContentResolver().openInputStream(parsed)) {
            return stream != null ? BitmapFactory.decodeStream(stream) : null;
        } catch (Exception e) {
            return null;
        }
    }

    /** The small icon: a drawable named {@code ferroui_notification}, else the application icon. */
    private static int smallIcon(Context context) {
        int icon = context.getResources().getIdentifier("ferroui_notification", "drawable", context.getPackageName());
        if (icon == 0) {
            icon = context.getApplicationInfo().icon;
        }
        return icon != 0 ? icon : android.R.drawable.ic_dialog_info;
    }

    /** The intent of an activation: the main activity, with the arguments. */
    private static PendingIntent activation(
            Context context, int requestCode, int id, String androidTag, String argument,
            boolean button, String[] inputIds, boolean mutable) {
        Intent launch = context.getPackageManager().getLaunchIntentForPackage(context.getPackageName());
        if (launch == null) {
            return null;
        }
        launch.setPackage(context.getPackageName());
        launch.addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        launch.putExtra(EXTRA_ARGUMENT, argument != null ? argument : "");
        launch.putExtra(EXTRA_ID, id);
        launch.putExtra(EXTRA_TAG, androidTag);
        launch.putExtra(EXTRA_BUTTON, button);
        if (inputIds != null) {
            launch.putExtra(EXTRA_INPUT_IDS, inputIds);
        }
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= 23) {
            // A reply needs the system to add the text: the intent is mutable then.
            flags |= mutable && Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : PendingIntent.FLAG_IMMUTABLE;
        }
        return PendingIntent.getActivity(context, requestCode, launch, flags);
    }

    /** The tag of the system for a tag and a group of the framework. */
    private static String androidTag(String tag, String group) {
        return (group != null ? group : "") + UNIT + (tag != null ? tag : "");
    }

    /**
     * Shows a notification; answers null, or the message of the failure. A notification with a
     * tag replaces the one with the same tag and group; one without replaces the one with its id.
     */
    @SuppressWarnings("deprecation")
    static String show(
            Context context, int id, String tag, String group, String title, String body,
            String attribution, String argument, String[] buttonTitles, String[] buttonArguments,
            String[] buttonInputs, String[] inputIds, String[] inputLabels, long when, long timeoutMillis,
            int flags, String category, String largeIcon, String bigPicture) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null) {
            return "The notification service is not available.";
        }
        ensureChannels(context);
        String channel = (flags & FLAG_SUPPRESS_DISPLAY) != 0
                ? CHANNEL_SILENT
                : (flags & FLAG_HIGH) != 0 ? CHANNEL_HIGH : CHANNEL_DEFAULT;
        Notification.Builder builder = Build.VERSION.SDK_INT >= 26
                ? new Notification.Builder(context, channel)
                : new Notification.Builder(context);
        builder.setSmallIcon(smallIcon(context));
        if (title != null) {
            builder.setContentTitle(title);
        }
        if (body != null) {
            builder.setContentText(body);
            builder.setStyle(new Notification.BigTextStyle().bigText(body));
        }
        if (attribution != null) {
            builder.setSubText(attribution);
        }
        if (group != null) {
            builder.setGroup(group);
        }
        if (category != null) {
            builder.setCategory(category);
        }
        if ((flags & FLAG_SHOW_WHEN) != 0) {
            builder.setWhen(when);
            builder.setShowWhen(true);
        }
        if (timeoutMillis > 0 && Build.VERSION.SDK_INT >= 26) {
            builder.setTimeoutAfter(timeoutMillis);
        }
        if ((flags & FLAG_SILENT) != 0 && Build.VERSION.SDK_INT >= 31) {
            builder.setSilent(true);
        }
        if (Build.VERSION.SDK_INT < 26) {
            builder.setPriority((flags & FLAG_HIGH) != 0 ? Notification.PRIORITY_HIGH : Notification.PRIORITY_DEFAULT);
        }
        Bitmap logo = bitmap(context, largeIcon);
        if (logo != null) {
            builder.setLargeIcon(logo);
        }
        Bitmap picture = bitmap(context, bigPicture);
        if (picture != null) {
            builder.setStyle(new Notification.BigPictureStyle().bigPicture(picture).setSummaryText(body));
        }

        String systemTag = androidTag(tag, group);
        int notifyId = tag != null ? 0 : id;
        PendingIntent content = activation(context, id * 8, notifyId, systemTag, argument, false, null, false);
        if (content != null) {
            builder.setContentIntent(content);
        }
        builder.setAutoCancel(true);
        Bundle extras = new Bundle();
        extras.putInt(EXTRA_ID, id);
        builder.addExtras(extras);

        for (int index = 0; index < buttonTitles.length; index++) {
            String input = buttonInputs[index];
            RemoteInput remoteInput = null;
            if (input != null) {
                String label = null;
                for (int field = 0; field < inputIds.length; field++) {
                    if (inputIds[field].equals(input)) {
                        label = inputLabels[field];
                    }
                }
                remoteInput = new RemoteInput.Builder(input).setLabel(label).build();
            }
            PendingIntent action = activation(context, id * 8 + 1 + index, notifyId, systemTag,
                    buttonArguments[index], true, input != null ? new String[] { input } : null, input != null);
            if (action == null) {
                continue;
            }
            Notification.Action.Builder actionBuilder = new Notification.Action.Builder(
                    Icon.createWithResource(context, smallIcon(context)), buttonTitles[index], action);
            if (remoteInput != null) {
                actionBuilder.addRemoteInput(remoteInput);
            }
            builder.addAction(actionBuilder.build());
        }

        try {
            manager.notify(systemTag, notifyId, builder.build());
        } catch (RuntimeException e) {
            return String.valueOf(e.getMessage());
        }
        return null;
    }

    /** Removes the notifications that are shown and match. */
    static String remove(Context context, int kind, int id, String tag, String group) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null) {
            return "The notification service is not available.";
        }
        if (kind == REMOVE_ALL) {
            manager.cancelAll();
            return null;
        }
        for (StatusBarNotification shown : manager.getActiveNotifications()) {
            String systemTag = shown.getTag();
            if (systemTag == null) {
                continue;
            }
            int unit = systemTag.indexOf(UNIT);
            if (unit < 0) {
                continue;
            }
            String shownGroup = systemTag.substring(0, unit);
            String shownTag = systemTag.substring(unit + 1);
            boolean matches;
            switch (kind) {
                case REMOVE_ID:
                    matches = shown.getNotification().extras.getInt(EXTRA_ID, -1) == id;
                    break;
                case REMOVE_TAG:
                    matches = !shownTag.isEmpty() && shownTag.equals(tag);
                    break;
                case REMOVE_TAG_AND_GROUP:
                    matches = !shownTag.isEmpty() && shownTag.equals(tag) && shownGroup.equals(group);
                    break;
                case REMOVE_GROUP:
                    matches = !shownGroup.isEmpty() && shownGroup.equals(group);
                    break;
                default:
                    matches = false;
                    break;
            }
            if (matches) {
                manager.cancel(systemTag, shown.getId());
            }
        }
        return null;
    }
}
