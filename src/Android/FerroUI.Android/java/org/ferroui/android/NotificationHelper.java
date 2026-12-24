package org.ferroui.android;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.RemoteInput;
import android.content.Context;
import android.content.Intent;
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
 * The notifications of the application (#1276, #1867): three channels, the notification built
 * with the platform's {@link Notification.Builder} from what the native side passes, buttons with
 * {@link RemoteInput} text boxes, and the removals, through the notification manager of the
 * system. A tap on a notification or on one of its buttons starts the launch activity of the
 * application with the arguments of what was tapped in the extra {@link #EXTRA_ARGUMENTS}; the
 * activity passes every intent it is given to {@link #handleIntent}, which reports the activation
 * to the native side through {@link NativeCallback#invoke} (kind {@link #RESULT_ACTIVATED}, the
 * encoded arguments and the text boxes as texts) while the service is registered. The activation
 * that started the application waits in {@link #takeLaunchActivation}.
 *
 * The methods are called on the UI thread only.
 */
final class NotificationHelper {
    private NotificationHelper() { }

    static final int RESULT_ACTIVATED = 1;

    /** The channel of the notifications of the application. */
    static final String CHANNEL_ID = "org.ferroui.android.notifications";

    /** The channel of the important notifications (high importance: a heads-up notification). */
    static final String IMPORTANT_CHANNEL_ID = "org.ferroui.android.notifications.important";

    /** The channel of the notifications that play no sound and show no heads-up notification. */
    static final String SILENT_CHANNEL_ID = "org.ferroui.android.notifications.silent";

    /** The extra of the launch intent with the arguments of what was tapped. */
    static final String EXTRA_ARGUMENTS = "org.ferroui.android.notification.arguments";
    private static final String EXTRA_ID = "org.ferroui.android.notification.id";
    private static final String EXTRA_TAG = "org.ferroui.android.notification.tag";
    private static final String EXTRA_INPUT_IDS = "org.ferroui.android.notification.input_ids";
    private static final String EXTRA_BUTTON = "org.ferroui.android.notification.button";

    // The flags of a notification, as the native side sets them
    // (`android_app_notification_manager.rs`).
    static final int FLAG_HIGH = 1;
    static final int FLAG_SILENT = 2;
    static final int FLAG_SUPPRESS_DISPLAY = 4;
    static final int FLAG_SHOW_WHEN = 8;
    static final int FLAG_STAYS = 16;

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

    /** The most actions the system shows on a notification. */
    private static final int MAX_ACTIONS = 3;

    /** Separate the parts of the tag of the system and of an encoded list of text boxes. */
    private static final char UNIT = '\u001f';
    private static final char RECORD = '\u001e';

    /** The request code of the permission to post notifications. */
    private static final int PERMISSION_REQUEST = 0x4e6f;

    private static final String POST_NOTIFICATIONS = "android.permission.POST_NOTIFICATIONS";

    private static final String PREFERENCES = "org.ferroui.android.notifications";
    private static final String PREFERENCE_ASKED = "permission_asked";

    /** The callback of the native side, 0 while the service is not registered. */
    private static long callback;
    /** The activation that started the application, until the native side takes it. */
    private static String[] launchActivation;

    private static NotificationManager manager(Context context) {
        return context.getSystemService(NotificationManager.class);
    }

    /** Sets the callback the activations are reported to; 0 stops reporting them. */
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
     * Called by the activity with each intent it is given: reads the activation of a tap on a
     * notification or on one of its buttons. The arguments are removed from the intent, so that a
     * recreated activity does not report them again.
     */
    static void handleIntent(Context context, Intent intent) {
        if (intent == null || !intent.hasExtra(EXTRA_ARGUMENTS)) {
            return;
        }
        String arguments = intent.getStringExtra(EXTRA_ARGUMENTS);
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
            // An action does not remove its notification.
            NotificationManager manager = manager(context);
            if (manager != null) {
                manager.cancel(intent.getStringExtra(EXTRA_TAG), intent.getIntExtra(EXTRA_ID, 0));
            }
        }
        intent.removeExtra(EXTRA_ARGUMENTS);
        String[] activation = { arguments != null ? arguments : "", inputs.toString() };
        if (callback != 0) {
            NativeCallback.invoke(callback, RESULT_ACTIVATED, 0, 0, false, false, activation[0], activation[1]);
        } else {
            launchActivation = activation;
        }
    }

    /**
     * Creates the channels of the application, each named after the application as #1276 names
     * its channels; creating them again keeps the settings of the user.
     */
    static void ensureChannels(Context context) {
        NotificationManager manager = manager(context);
        if (manager == null) {
            return;
        }
        CharSequence label = context.getApplicationInfo().loadLabel(context.getPackageManager());
        manager.createNotificationChannel(new NotificationChannel(
                CHANNEL_ID, label, NotificationManager.IMPORTANCE_DEFAULT));
        manager.createNotificationChannel(new NotificationChannel(
                IMPORTANT_CHANNEL_ID, label, NotificationManager.IMPORTANCE_HIGH));
        manager.createNotificationChannel(new NotificationChannel(
                SILENT_CHANNEL_ID, label, NotificationManager.IMPORTANCE_LOW));
    }

    /** Removes the notifications and the channels, and with them the settings of the user. */
    static void deleteChannels(Context context) {
        NotificationManager manager = manager(context);
        if (manager == null) {
            return;
        }
        manager.cancelAll();
        manager.deleteNotificationChannel(CHANNEL_ID);
        manager.deleteNotificationChannel(IMPORTANT_CHANNEL_ID);
        manager.deleteNotificationChannel(SILENT_CHANNEL_ID);
    }

    /** Whether the user allows the notifications of the application. */
    static boolean canPost(Context context) {
        NotificationManager manager = manager(context);
        if (manager == null || !manager.areNotificationsEnabled()) {
            return false;
        }
        return Build.VERSION.SDK_INT < 33
            || context.checkSelfPermission(POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED;
    }

    /**
     * Whether the application may show notifications now; on Android 13 and later, whether the
     * user was not asked yet.
     */
    static int setting(Context context) {
        if (canPost(context)) {
            return SETTING_ENABLED;
        }
        if (Build.VERSION.SDK_INT >= 33
                && context.checkSelfPermission(POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
                && !context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
                        .getBoolean(PREFERENCE_ASKED, false)) {
            return SETTING_NOT_DETERMINED;
        }
        return SETTING_DISABLED_FOR_APPLICATION;
    }

    /** Remembers that the permission was asked for, which tells a refusal from a question to ask. */
    static void markPermissionAsked(Context context) {
        context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
            .edit().putBoolean(PREFERENCE_ASKED, true).apply();
    }

    /** Asks the user for the permission to post notifications (Android 13 and later). */
    static void requestPermission(Activity activity) {
        if (activity != null && Build.VERSION.SDK_INT >= 33
            && activity.checkSelfPermission(POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            markPermissionAsked(activity);
            activity.requestPermissions(new String[] { POST_NOTIFICATIONS }, PERMISSION_REQUEST);
        }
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
        } catch (Exception exception) {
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

    /** The intent of an activation: the launch activity, with the arguments. */
    private static PendingIntent activation(
            Context context, int requestCode, int id, String systemTag, String arguments,
            boolean button, String[] inputIds) {
        Intent launch = context.getPackageManager().getLaunchIntentForPackage(context.getPackageName());
        if (launch == null) {
            return null;
        }
        launch.setPackage(context.getPackageName());
        launch.addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        launch.putExtra(EXTRA_ARGUMENTS, arguments != null ? arguments : "");
        launch.putExtra(EXTRA_ID, id);
        launch.putExtra(EXTRA_TAG, systemTag);
        launch.putExtra(EXTRA_BUTTON, button);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (inputIds != null) {
            launch.putExtra(EXTRA_INPUT_IDS, inputIds);
            // The system adds the text of a reply to the intent: it is mutable then (explicit, as
            // Android 14 requires).
            if (Build.VERSION.SDK_INT >= 31) {
                flags |= PendingIntent.FLAG_MUTABLE;
            }
        } else {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        return PendingIntent.getActivity(context, requestCode, launch, flags);
    }

    /** The intent of a button that opens a URI in place of activating the application. */
    private static PendingIntent view(Context context, int requestCode, String uri) {
        Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(uri));
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        return PendingIntent.getActivity(
                context, requestCode, intent, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    /** The tag of the system for a tag and a group of the framework. */
    private static String systemTag(String tag, String group) {
        return (group != null ? group : "") + UNIT + (tag != null ? tag : "");
    }

    /**
     * Posts a notification; answers null, or the message of the failure. A notification with a
     * tag replaces the one with the same tag and group; one without replaces the one with its id.
     * {@code progress} is the value of the progress bar from 0 to 100, or -1 for none.
     */
    static String show(
            Context context, int id, String tag, String group, String title, String body,
            String attribution, String arguments, String[] buttonTitles, String[] buttonArguments,
            String[] buttonInputs, String[] buttonUris, String[] inputIds, String[] inputLabels,
            long when, long timeoutMillis, int progress, int flags, String category,
            String largeIcon, String bigPicture) {
        try {
            NotificationManager manager = manager(context);
            if (manager == null) {
                return "the notification service is not available";
            }
            ensureChannels(context);
            String channel = (flags & (FLAG_SUPPRESS_DISPLAY | FLAG_SILENT)) != 0
                    ? SILENT_CHANNEL_ID
                    : (flags & FLAG_HIGH) != 0 ? IMPORTANT_CHANNEL_ID : CHANNEL_ID;
            Notification.Builder builder = new Notification.Builder(context, channel)
                    .setSmallIcon(smallIcon(context))
                    .setAutoCancel((flags & FLAG_STAYS) == 0);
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
            if (timeoutMillis > 0) {
                builder.setTimeoutAfter(timeoutMillis);
            }
            if (progress >= 0) {
                builder.setProgress(100, progress, false);
            }
            Bitmap logo = bitmap(context, largeIcon);
            if (logo != null) {
                builder.setLargeIcon(logo);
            }
            Bitmap picture = bitmap(context, bigPicture);
            if (picture != null) {
                builder.setStyle(new Notification.BigPictureStyle().bigPicture(picture).setSummaryText(body));
            }

            String systemTag = systemTag(tag, group);
            int notifyId = tag != null ? 0 : id;
            // Each pending intent of a shown notification has its own request code: the system
            // keeps one pending intent for equal intents with the same code.
            int requestCode = id * (MAX_ACTIONS + 1);
            PendingIntent content = activation(context, requestCode, notifyId, systemTag, arguments, false, null);
            if (content != null) {
                builder.setContentIntent(content);
            }
            Bundle extras = new Bundle();
            extras.putInt(EXTRA_ID, id);
            builder.addExtras(extras);

            int actions = Math.min(buttonTitles.length, MAX_ACTIONS);
            for (int index = 0; index < actions; index++) {
                String uri = buttonUris[index];
                String input = buttonInputs[index];
                PendingIntent action = uri != null
                        ? view(context, requestCode + 1 + index, uri)
                        : activation(context, requestCode + 1 + index, notifyId, systemTag, buttonArguments[index],
                                true, input != null ? new String[] { input } : null);
                if (action == null) {
                    continue;
                }
                Notification.Action.Builder actionBuilder = new Notification.Action.Builder(
                        Icon.createWithResource(context, smallIcon(context)), buttonTitles[index], action);
                if (uri == null && input != null) {
                    String label = null;
                    for (int field = 0; field < inputIds.length; field++) {
                        if (inputIds[field].equals(input)) {
                            label = inputLabels[field];
                        }
                    }
                    actionBuilder.addRemoteInput(new RemoteInput.Builder(input).setLabel(label).build());
                }
                builder.addAction(actionBuilder.build());
            }

            manager.notify(systemTag, notifyId, builder.build());
            return null;
        } catch (RuntimeException exception) {
            return exception.toString();
        }
    }

    /** Removes the shown notifications that match. */
    static void remove(Context context, int kind, int id, String tag, String group) {
        try {
            NotificationManager manager = manager(context);
            if (manager == null) {
                return;
            }
            if (kind == REMOVE_ALL) {
                manager.cancelAll();
                return;
            }
            for (StatusBarNotification shown : manager.getActiveNotifications()) {
                String shownSystemTag = shown.getTag();
                int unit = shownSystemTag != null ? shownSystemTag.indexOf(UNIT) : -1;
                if (unit < 0) {
                    continue;
                }
                String shownGroup = shownSystemTag.substring(0, unit);
                String shownTag = shownSystemTag.substring(unit + 1);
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
                    manager.cancel(shownSystemTag, shown.getId());
                }
            }
        } catch (RuntimeException exception) {
            // A removal reports nothing.
        }
    }
}
