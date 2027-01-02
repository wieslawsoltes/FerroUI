package org.ferroui.android;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Person;
import android.app.RemoteInput;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Shader;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.service.notification.StatusBarNotification;

import java.io.InputStream;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.function.Predicate;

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
 * A button that activates the application in the background sends its intent to
 * {@link NotificationReceiver} instead, which shows no activity: the system lets the application
 * run until the native side calls {@link #finish} with the number of the activation.
 *
 * A notification of a conversation shows its messages ({@link Notification.MessagingStyle}) and,
 * from Android 11 on, is one of the conversations of the system, for which the conversation is a
 * long-lived shortcut of the application. Two notifications or more with one group have a summary,
 * by which the system shows them as one.
 *
 * The methods are called on the UI thread only, except {@link #finish}.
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
    static final int FLAG_ROUND_ICON = 32;
    static final int FLAG_GROUP_CONVERSATION = 64;

    // The texts of a notification, by their place in the array of `show`.
    private static final int TEXT_TAG = 0;
    private static final int TEXT_GROUP = 1;
    private static final int TEXT_TITLE = 2;
    private static final int TEXT_BODY = 3;
    private static final int TEXT_ATTRIBUTION = 4;
    private static final int TEXT_ARGUMENTS = 5;
    private static final int TEXT_CATEGORY = 6;
    private static final int TEXT_LARGE_ICON = 7;
    private static final int TEXT_BIG_PICTURE = 8;
    private static final int TEXT_CHANNEL = 9;
    private static final int TEXT_HEADER_ID = 10;
    private static final int TEXT_HEADER_TITLE = 11;
    private static final int TEXT_HEADER_ARGUMENTS = 12;
    private static final int TEXT_CONVERSATION = 13;
    private static final int TEXT_CONVERSATION_TITLE = 14;
    private static final int TEXT_CONVERSATION_IMAGE = 15;
    private static final int TEXT_USER_NAME = 16;

    // The strings of a button: the title, the arguments, the text box it sends, the URI it opens,
    // and whether it activates the application in the background (not null).
    private static final int BUTTON_SIZE = 5;

    // The strings of a message: the text, the time in milliseconds, and the id, the name and the
    // image of its sender (null for the user of the device).
    private static final int MESSAGE_SIZE = 5;

    // The flags of a channel.
    static final int CHANNEL_VIBRATES = 1;
    static final int CHANNEL_SHOWS_BADGE = 2;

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

    /** The id of the summary of a group, whose tag is {@link #RECORD} and the group. */
    private static final int SUMMARY_ID = 0;

    /** The group of a silent notification without one, in a channel of the application. */
    private static final String SILENT_GROUP = "org.ferroui.android.notifications.silent";

    /** What the ids of the shortcuts of the conversations start with. */
    private static final String SHORTCUT_PREFIX = "org.ferroui.conversation.";

    /** The side of the icon of a shortcut, at most. */
    private static final int MAX_ICON_SIZE = 256;

    /** The request code of the permission to post notifications. */
    private static final int PERMISSION_REQUEST = 0x4e6f;

    private static final String POST_NOTIFICATIONS = "android.permission.POST_NOTIFICATIONS";

    private static final String PREFERENCES = "org.ferroui.android.notifications";
    private static final String PREFERENCE_ASKED = "permission_asked";

    /** The callback of the native side, 0 while the service is not registered. */
    private static long callback;
    /** The activation that started the application, until the native side takes it. */
    private static String[] launchActivation;
    /** The activations in the background the system waits for, by their numbers. */
    private static final Map<Long, BroadcastReceiver.PendingResult> BACKGROUND = new HashMap<>();
    private static long lastBackground;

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
        handle(context, intent, 0);
    }

    /**
     * Called by {@link NotificationReceiver} with the activation of a button in the background;
     * the system lets the application run until `result` is finished.
     */
    static void handleBackground(Context context, Intent intent, BroadcastReceiver.PendingResult result) {
        long number;
        synchronized (BACKGROUND) {
            number = ++lastBackground;
            BACKGROUND.put(number, result);
        }
        boolean reported = false;
        try {
            reported = handle(context, intent, number);
        } finally {
            if (!reported) {
                finish(number);
            }
        }
    }

    /** Tells the system that the activation with this number was handled; on any thread. */
    static void finish(long number) {
        BroadcastReceiver.PendingResult result;
        synchronized (BACKGROUND) {
            result = BACKGROUND.remove(number);
        }
        if (result != null) {
            result.finish();
        }
    }

    /** Whether the native side was told of the activation, the background one of this number. */
    private static boolean handle(Context context, Intent intent, long background) {
        if (intent == null || !intent.hasExtra(EXTRA_ARGUMENTS)) {
            return false;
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
                String tag = intent.getStringExtra(EXTRA_TAG);
                int id = intent.getIntExtra(EXTRA_ID, 0);
                cancel(manager, shown -> shown.getId() == id && shown.getTag() != null && shown.getTag().equals(tag));
            }
        }
        intent.removeExtra(EXTRA_ARGUMENTS);
        String[] activation = { arguments != null ? arguments : "", inputs.toString() };
        if (callback != 0) {
            return NativeCallback.invoke(
                    callback, RESULT_ACTIVATED, background, 0, false, false, activation[0], activation[1]);
        }
        launchActivation = activation;
        return false;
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

    /**
     * Creates a channel of the application, or gives the one with its id its name and
     * description; {@code importance} is one of {@code NotificationManager.IMPORTANCE_*}.
     */
    static void createChannel(
            Context context, String id, String name, String description, int importance, String sound, int flags) {
        NotificationManager manager = manager(context);
        if (manager == null) {
            return;
        }
        NotificationChannel channel = new NotificationChannel(id, name, importance);
        channel.setDescription(description);
        channel.enableVibration((flags & CHANNEL_VIBRATES) != 0);
        channel.setShowBadge((flags & CHANNEL_SHOWS_BADGE) != 0);
        if (sound != null) {
            channel.setSound(Uri.parse(sound), new AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_NOTIFICATION)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build());
        }
        manager.createNotificationChannel(channel);
    }

    /** Removes a channel of the application; the system removes its notifications. */
    static void deleteChannel(Context context, String id) {
        NotificationManager manager = manager(context);
        if (manager != null) {
            manager.deleteNotificationChannel(id);
        }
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

    /** The middle of a bitmap as a circle. */
    private static Bitmap round(Bitmap source) {
        int side = Math.min(source.getWidth(), source.getHeight());
        float scale = Math.min(1f, (float) MAX_ICON_SIZE / side);
        int size = Math.max(1, Math.round(side * scale));
        Matrix matrix = new Matrix();
        matrix.setTranslate((side - source.getWidth()) / 2f, (side - source.getHeight()) / 2f);
        matrix.postScale(scale, scale);
        BitmapShader shader = new BitmapShader(source, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
        shader.setLocalMatrix(matrix);
        Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        paint.setShader(shader);
        Bitmap result = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
        new Canvas(result).drawCircle(size / 2f, size / 2f, size / 2f, paint);
        return result;
    }

    /** The round icon of a person or a conversation; null without a picture. */
    private static Icon roundIcon(Context context, String uri) {
        Bitmap picture = bitmap(context, uri);
        return picture != null ? Icon.createWithBitmap(round(picture)) : null;
    }

    /** The small icon: a drawable named {@code ferroui_notification}, else the application icon. */
    private static int smallIcon(Context context) {
        int icon = context.getResources().getIdentifier("ferroui_notification", "drawable", context.getPackageName());
        if (icon == 0) {
            icon = context.getApplicationInfo().icon;
        }
        return icon != 0 ? icon : android.R.drawable.ic_dialog_info;
    }

    /** The intent that starts the launch activity of the application, or brings it to the front. */
    private static Intent launch(Context context) {
        Intent launch = context.getPackageManager().getLaunchIntentForPackage(context.getPackageName());
        if (launch == null) {
            return null;
        }
        launch.setPackage(context.getPackageName());
        return launch.addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
    }

    /**
     * The intent for {@link NotificationReceiver}; null when the manifest of the application does
     * not declare the receiver.
     */
    private static Intent broadcast(Context context) {
        Intent intent = new Intent(context, NotificationReceiver.class);
        if (context.getPackageManager().queryBroadcastReceivers(intent, 0).isEmpty()) {
            return null;
        }
        return intent.addFlags(Intent.FLAG_RECEIVER_FOREGROUND);
    }

    /**
     * The intent of an activation with its arguments: for the launch activity, or for the receiver
     * when the application stays in the background.
     */
    private static PendingIntent activation(
            Context context, int requestCode, int id, String systemTag, String arguments,
            boolean button, String[] inputIds, boolean background) {
        Intent receiver = background ? broadcast(context) : null;
        Intent launch = receiver != null ? receiver : launch(context);
        if (launch == null) {
            return null;
        }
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
        return receiver != null
                ? PendingIntent.getBroadcast(context, requestCode, receiver, flags)
                : PendingIntent.getActivity(context, requestCode, launch, flags);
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

    /** A person of a conversation, as the system shows one. */
    private static Person person(Context context, String id, String name, String image) {
        return new Person.Builder()
                .setKey(id)
                .setName(name)
                .setIcon(roundIcon(context, image))
                .build();
    }

    /** The name the messages of the user are shown under: the one given, or the application's. */
    private static CharSequence userName(Context context, String name) {
        return name != null ? name : context.getApplicationInfo().loadLabel(context.getPackageManager());
    }

    /** The messages of a conversation, the senders with their pictures from Android 9 on. */
    @SuppressWarnings("deprecation")
    private static Notification.MessagingStyle messages(
            Context context, String[] texts, String[] messages, int flags, Uri picture) {
        boolean people = Build.VERSION.SDK_INT >= 28;
        boolean isGroup = (flags & FLAG_GROUP_CONVERSATION) != 0;
        CharSequence userName = userName(context, texts[TEXT_USER_NAME]);
        Notification.MessagingStyle style = people
                ? new Notification.MessagingStyle(new Person.Builder().setName(userName).build())
                : new Notification.MessagingStyle(userName);
        if (isGroup) {
            // A title is what tells a group from a conversation with one person before Android 9.
            style.setConversationTitle(texts[TEXT_CONVERSATION_TITLE]);
        }
        if (people) {
            style.setGroupConversation(isGroup);
        }
        Map<String, Person> known = new HashMap<>();
        for (int at = 0; at + MESSAGE_SIZE <= messages.length; at += MESSAGE_SIZE) {
            String text = messages[at];
            long time = Long.parseLong(messages[at + 1]);
            String senderId = messages[at + 2];
            String senderName = messages[at + 3];
            Notification.MessagingStyle.Message message;
            if (!people) {
                message = new Notification.MessagingStyle.Message(text, time, senderId != null ? senderName : null);
            } else if (senderId == null) {
                message = new Notification.MessagingStyle.Message(text, time, (Person) null);
            } else {
                Person sender = known.get(senderId);
                if (sender == null) {
                    sender = person(context, senderId, senderName, messages[at + 4]);
                    known.put(senderId, sender);
                }
                message = new Notification.MessagingStyle.Message(text, time, sender);
            }
            if (picture != null && at + 2 * MESSAGE_SIZE > messages.length) {
                // The picture is that of the last message.
                String type = context.getContentResolver().getType(picture);
                message.setData(type != null && type.startsWith("image/") ? type : "image/*", picture);
            }
            style.addMessage(message);
        }
        return style;
    }

    /**
     * Publishes the conversation as a long-lived shortcut, for which the system shows the
     * notification among the conversations; answers the id of the shortcut. The system keeps as
     * many shortcuts as it shows, so an old one makes room.
     */
    private static String publishConversation(Context context, String[] texts, String[] messages) {
        ShortcutManager shortcuts = context.getSystemService(ShortcutManager.class);
        Intent intent = launch(context);
        if (Build.VERSION.SDK_INT < 30 || shortcuts == null || intent == null) {
            return null;
        }
        // The last one who wrote is the other one of a conversation between two.
        String senderId = null;
        String senderName = null;
        String senderImage = null;
        for (int at = 0; at + MESSAGE_SIZE <= messages.length; at += MESSAGE_SIZE) {
            if (messages[at + 2] != null) {
                senderId = messages[at + 2];
                senderName = messages[at + 3];
                senderImage = messages[at + 4];
            }
        }
        String label = texts[TEXT_CONVERSATION_TITLE] != null ? texts[TEXT_CONVERSATION_TITLE] : senderName;
        if (label == null || label.isEmpty()) {
            return null;
        }
        String id = SHORTCUT_PREFIX + texts[TEXT_CONVERSATION];
        intent.setAction(Intent.ACTION_VIEW);
        intent.putExtra(EXTRA_ARGUMENTS, texts[TEXT_ARGUMENTS] != null ? texts[TEXT_ARGUMENTS] : "");
        ShortcutInfo.Builder shortcut = new ShortcutInfo.Builder(context, id)
                .setShortLabel(label)
                .setLongLived(true)
                .setCategories(Collections.singleton(ShortcutInfo.SHORTCUT_CATEGORY_CONVERSATION))
                .setIntent(intent);
        if (senderId != null) {
            shortcut.setPerson(person(context, senderId, senderName, null));
        }
        String image = texts[TEXT_CONVERSATION_IMAGE] != null ? texts[TEXT_CONVERSATION_IMAGE] : senderImage;
        Icon icon = roundIcon(context, image);
        if (icon != null) {
            shortcut.setIcon(icon);
        }
        shortcuts.pushDynamicShortcut(shortcut.build());
        return id;
    }

    /**
     * Posts a notification; answers null, or the message of the failure. A notification with a
     * tag replaces the one with the same tag and group; one without replaces the one with its id.
     * {@code progress} is the value of the progress bar from 0 to 100, or -1 for none;
     * {@code texts} are the texts at {@code TEXT_*}; {@code buttons} {@link #BUTTON_SIZE} strings
     * for each button; {@code inputs} the id and the label of each text box; {@code messages}
     * {@link #MESSAGE_SIZE} strings for each message of the conversation.
     */
    static String show(
            Context context, int id, int flags, int progress, long when, long timeoutMillis,
            String[] texts, String[] buttons, String[] inputs, String[] messages) {
        try {
            NotificationManager manager = manager(context);
            if (manager == null) {
                return "the notification service is not available";
            }
            ensureChannels(context);
            boolean silent = (flags & (FLAG_SUPPRESS_DISPLAY | FLAG_SILENT)) != 0;
            String channel = texts[TEXT_CHANNEL];
            if (channel != null && manager.getNotificationChannel(channel) == null) {
                return "the application made no channel \"" + channel + "\"";
            }
            boolean ownChannel = channel != null;
            if (!ownChannel) {
                channel = silent
                        ? SILENT_CHANNEL_ID
                        : (flags & FLAG_HIGH) != 0 ? IMPORTANT_CHANNEL_ID : CHANNEL_ID;
            }
            String title = texts[TEXT_TITLE];
            String body = texts[TEXT_BODY];
            String group = texts[TEXT_GROUP] != null ? texts[TEXT_GROUP] : texts[TEXT_HEADER_ID];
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
            if (texts[TEXT_ATTRIBUTION] != null) {
                builder.setSubText(texts[TEXT_ATTRIBUTION]);
            }
            if (group != null) {
                builder.setGroup(group);
            }
            if (silent && ownChannel) {
                // The channel decides on the sound; a notification of a group that leaves the alert
                // to its summary makes none.
                if (group == null) {
                    builder.setGroup(SILENT_GROUP);
                }
                builder.setGroupAlertBehavior(Notification.GROUP_ALERT_SUMMARY);
            }
            if (texts[TEXT_CATEGORY] != null) {
                builder.setCategory(texts[TEXT_CATEGORY]);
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
            Bitmap logo = bitmap(context, texts[TEXT_LARGE_ICON]);
            if (logo != null) {
                builder.setLargeIcon((flags & FLAG_ROUND_ICON) != 0 ? round(logo) : logo);
            }
            // The system reads the picture of a message itself, which it can for a content URI.
            String pictureUri = texts[TEXT_BIG_PICTURE];
            boolean sharedPicture = pictureUri != null && pictureUri.startsWith("content:");
            boolean conversation = texts[TEXT_CONVERSATION] != null && messages.length >= MESSAGE_SIZE;
            Bitmap picture = conversation && sharedPicture ? null : bitmap(context, pictureUri);
            if (picture != null) {
                builder.setStyle(new Notification.BigPictureStyle().bigPicture(picture).setSummaryText(body));
            } else if (conversation) {
                builder.setStyle(messages(
                        context, texts, messages, flags, sharedPicture ? Uri.parse(pictureUri) : null));
            }
            if (conversation && Build.VERSION.SDK_INT >= 30) {
                String shortcut = publishConversation(context, texts, messages);
                if (shortcut != null) {
                    builder.setShortcutId(shortcut);
                }
            }

            String systemTag = systemTag(texts[TEXT_TAG], texts[TEXT_GROUP]);
            int notifyId = texts[TEXT_TAG] != null ? 0 : id;
            // Each pending intent of a shown notification has its own request code: the system
            // keeps one pending intent for equal intents with the same code.
            int requestCode = id * (MAX_ACTIONS + 1);
            PendingIntent content = activation(
                    context, requestCode, notifyId, systemTag, texts[TEXT_ARGUMENTS], false, null, false);
            if (content != null) {
                builder.setContentIntent(content);
            }
            Bundle extras = new Bundle();
            extras.putInt(EXTRA_ID, id);
            builder.addExtras(extras);

            int actions = Math.min(buttons.length / BUTTON_SIZE, MAX_ACTIONS);
            for (int index = 0; index < actions; index++) {
                int at = index * BUTTON_SIZE;
                String input = buttons[at + 2];
                String uri = buttons[at + 3];
                PendingIntent action = uri != null
                        ? view(context, requestCode + 1 + index, uri)
                        : activation(context, requestCode + 1 + index, notifyId, systemTag, buttons[at + 1],
                                true, input != null ? new String[] { input } : null, buttons[at + 4] != null);
                if (action == null) {
                    continue;
                }
                Notification.Action.Builder actionBuilder = new Notification.Action.Builder(
                        Icon.createWithResource(context, smallIcon(context)), buttons[at], action);
                if (uri == null && input != null) {
                    String label = null;
                    for (int field = 0; field + 1 < inputs.length; field += 2) {
                        if (inputs[field].equals(input)) {
                            label = inputs[field + 1];
                        }
                    }
                    actionBuilder.addRemoteInput(new RemoteInput.Builder(input).setLabel(label).build());
                    if (conversation && Build.VERSION.SDK_INT >= 28) {
                        // A watch and a car offer the reply of a message by this.
                        actionBuilder.setSemanticAction(Notification.Action.SEMANTIC_ACTION_REPLY);
                    }
                }
                builder.addAction(actionBuilder.build());
            }

            manager.notify(systemTag, notifyId, builder.build());
            if (group != null) {
                summarise(context, manager, group, channel, systemTag, notifyId, texts);
            }
            return null;
        } catch (RuntimeException exception) {
            return exception.toString();
        }
    }

    /** Whether a shown notification is the summary of a group. */
    private static boolean isSummary(StatusBarNotification shown) {
        return (shown.getNotification().flags & Notification.FLAG_GROUP_SUMMARY) != 0;
    }

    /**
     * Posts the summary of a group once a second notification of it is shown: the system shows the
     * notifications of a group as one only with a summary. It makes no sound of its own. A tap on
     * it activates the application with the arguments of the header; without a header it brings the
     * application to the front.
     */
    private static void summarise(
            Context context, NotificationManager manager, String group, String channel,
            String systemTag, int notifyId, String[] texts) {
        boolean others = false;
        for (StatusBarNotification shown : manager.getActiveNotifications()) {
            others |= group.equals(shown.getNotification().getGroup()) && !isSummary(shown)
                    && (shown.getId() != notifyId || !systemTag.equals(shown.getTag()));
        }
        if (!others) {
            return;
        }
        CharSequence title = texts[TEXT_HEADER_TITLE] != null
                ? texts[TEXT_HEADER_TITLE]
                : context.getApplicationInfo().loadLabel(context.getPackageManager());
        String summaryTag = RECORD + group;
        Notification.Builder summary = new Notification.Builder(context, channel)
                .setSmallIcon(smallIcon(context))
                .setContentTitle(title)
                .setGroup(group)
                .setGroupSummary(true)
                .setGroupAlertBehavior(Notification.GROUP_ALERT_CHILDREN)
                .setOnlyAlertOnce(true)
                .setAutoCancel(true);
        int requestCode = summaryTag.hashCode();
        PendingIntent content = null;
        if (texts[TEXT_HEADER_ID] != null) {
            content = activation(
                    context, requestCode, SUMMARY_ID, summaryTag, texts[TEXT_HEADER_ARGUMENTS], false, null, false);
        } else {
            Intent launch = launch(context);
            if (launch != null) {
                content = PendingIntent.getActivity(
                        context, requestCode, launch.setAction(summaryTag),
                        PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
            }
        }
        if (content != null) {
            summary.setContentIntent(content);
        }
        manager.notify(summaryTag, SUMMARY_ID, summary.build());
    }

    /** Removes the shown notifications that match, and the summary of a group that has none left. */
    private static void cancel(NotificationManager manager, Predicate<StatusBarNotification> matches) {
        Set<String> left = new HashSet<>();
        Set<String> emptied = new HashSet<>();
        for (StatusBarNotification shown : manager.getActiveNotifications()) {
            if (isSummary(shown)) {
                continue;
            }
            String group = shown.getNotification().getGroup();
            if (matches.test(shown)) {
                manager.cancel(shown.getTag(), shown.getId());
                emptied.add(group);
            } else {
                left.add(group);
            }
        }
        for (String group : emptied) {
            if (group != null && !left.contains(group)) {
                manager.cancel(RECORD + group, SUMMARY_ID);
            }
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
            cancel(manager, shown -> {
                String shownSystemTag = shown.getTag();
                int unit = shownSystemTag != null ? shownSystemTag.indexOf(UNIT) : -1;
                if (unit < 0) {
                    return false;
                }
                String shownGroup = shownSystemTag.substring(0, unit);
                String shownTag = shownSystemTag.substring(unit + 1);
                switch (kind) {
                    case REMOVE_ID:
                        return shown.getNotification().extras.getInt(EXTRA_ID, -1) == id;
                    case REMOVE_TAG:
                        return !shownTag.isEmpty() && shownTag.equals(tag);
                    case REMOVE_TAG_AND_GROUP:
                        return !shownTag.isEmpty() && shownTag.equals(tag) && shownGroup.equals(group);
                    case REMOVE_GROUP:
                        return !shownGroup.isEmpty() && shownGroup.equals(group);
                    default:
                        return false;
                }
            });
        } catch (RuntimeException exception) {
            // A removal reports nothing.
        }
    }
}
