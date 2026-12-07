package org.ferroui.android;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.ActivityNotFoundException;
import android.content.BroadcastReceiver;
import android.content.ClipData;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;

/**
 * The Sharesheet of the system for {@code DataTransferManager} (#1847): {@link Intent#ACTION_SEND}
 * or {@link Intent#ACTION_SEND_MULTIPLE} through {@link Intent#createChooser}, with the text, the
 * title, an image and files. Images and local files are copied to the share folder of the cache
 * and handed over as content URIs of {@link FerroShareProvider}, with a read permission and a
 * {@link ClipData} for the preview; content URIs of the storage API are handed over as they are.
 * The chosen target comes back through the chooser's {@link android.content.IntentSender}; the
 * result goes to the native side through {@link NativeCallback#invoke}: kind {@link #RESULT_SHARED}
 * with the target, or {@link #RESULT_CANCELLED}.
 */
final class FerroShare {
    private FerroShare() { }

    static final int RESULT_SHARED = 1;
    static final int RESULT_CANCELLED = 2;

    /** The request code of the chooser, which {@link FerroActivity#onActivityResult} hands here. */
    static final int REQUEST_CODE = 0x5eb1;

    /** The time a chosen target may take to be reported after the chooser closed. */
    private static final long CHOSEN_GRACE_MILLIS = 500;

    private static final String DIRECTORY_MIME_TYPE = "vnd.android.document/directory";

    /** The share that runs, until its result is reported. */
    private static Pending pending;

    private static final class Pending {
        final long callback;
        final Context context;
        BroadcastReceiver receiver;
        boolean done;

        Pending(long callback, Context context) {
            this.callback = callback;
            this.context = context;
        }

        void finish(int kind, String target) {
            if (done) {
                return;
            }
            done = true;
            if (pending == this) {
                pending = null;
            }
            if (receiver != null) {
                try {
                    context.unregisterReceiver(receiver);
                } catch (IllegalArgumentException e) {
                    // Not registered any more.
                }
                receiver = null;
            }
            NativeCallback.invoke(callback, kind, 0, 0, false, false, target, null);
        }
    }

    /** The folder of the files of a share in the cache of the application. */
    static File shareFolder(Context context) {
        return new File(context.getCacheDir(), "ferroui-share");
    }

    /** Removes the files of the earlier shares. */
    private static void clearFolder(File folder) {
        File[] files = folder.listFiles();
        if (files != null) {
            for (File file : files) {
                if (!file.delete()) {
                    file.deleteOnExit();
                }
            }
        }
    }

    private static void copy(InputStream input, File target) throws IOException {
        try (InputStream in = input; OutputStream out = new FileOutputStream(target)) {
            byte[] buffer = new byte[64 * 1024];
            int read;
            while ((read = in.read(buffer)) > 0) {
                out.write(buffer, 0, read);
            }
        }
    }

    /** A file name for the share folder that keeps the name and its extension. */
    private static String uniqueName(File folder, String name) {
        String safe = name.replace('/', '_');
        if (safe.isEmpty() || safe.startsWith(".")) {
            safe = "file" + safe;
        }
        String candidate = safe;
        for (int index = 1; new File(folder, candidate).exists(); index++) {
            int dot = safe.lastIndexOf('.');
            candidate = dot > 0
                    ? safe.substring(0, dot) + "-" + index + safe.substring(dot)
                    : safe + "-" + index;
        }
        return candidate;
    }

    /** The MIME type of the intent for the types of its streams. */
    private static String intentType(ArrayList<String> types, boolean hasText) {
        if (types.isEmpty()) {
            return "text/plain";
        }
        String first = types.get(0);
        boolean same = true;
        boolean sameMajor = true;
        String major = first.substring(0, Math.max(0, first.indexOf('/')));
        for (String type : types) {
            same &= type.equals(first);
            sameMajor &= type.startsWith(major + "/");
        }
        if (same && !hasText) {
            return first;
        }
        return sameMajor && !major.isEmpty() && !hasText ? major + "/*" : "*/*";
    }

    /**
     * Shows the Sharesheet; answers null when it is shown, else the message of the failure. A
     * share that still runs is reported as cancelled first.
     */
    @SuppressWarnings("deprecation")
    static String share(Activity activity, long callback, String title, String text, byte[] png, String[] files) {
        if (pending != null) {
            pending.finish(RESULT_CANCELLED, null);
        }
        File folder = shareFolder(activity);
        if (!folder.isDirectory() && !folder.mkdirs()) {
            return "The share folder cannot be created.";
        }
        clearFolder(folder);

        ArrayList<Uri> uris = new ArrayList<>();
        ArrayList<String> types = new ArrayList<>();
        try {
            if (png != null) {
                String name = uniqueName(folder, (title != null && !title.isEmpty() ? title : "image") + ".png");
                try (OutputStream out = new FileOutputStream(new File(folder, name))) {
                    out.write(png);
                }
                uris.add(FerroShareProvider.uriOf(activity, name));
                types.add("image/png");
            }
            for (String file : files) {
                Uri uri = Uri.parse(file);
                if ("file".equals(uri.getScheme()) && uri.getPath() != null) {
                    File source = new File(uri.getPath());
                    if (!source.isFile()) {
                        continue;
                    }
                    String name = uniqueName(folder, source.getName());
                    copy(new FileInputStream(source), new File(folder, name));
                    uris.add(FerroShareProvider.uriOf(activity, name));
                    types.add(FerroShareProvider.typeOf(name));
                } else if ("content".equals(uri.getScheme())) {
                    String type = activity.getContentResolver().getType(uri);
                    if (DIRECTORY_MIME_TYPE.equals(type)) {
                        continue;
                    }
                    uris.add(uri);
                    types.add(type != null ? type : "application/octet-stream");
                }
            }
        } catch (IOException | SecurityException e) {
            return String.valueOf(e.getMessage());
        }
        if (uris.isEmpty() && text == null) {
            return "There is nothing to share.";
        }

        Intent intent;
        if (uris.size() > 1) {
            intent = new Intent(Intent.ACTION_SEND_MULTIPLE);
            intent.putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris);
        } else {
            intent = new Intent(Intent.ACTION_SEND);
            if (uris.size() == 1) {
                intent.putExtra(Intent.EXTRA_STREAM, uris.get(0));
            }
        }
        intent.setType(intentType(types, text != null));
        if (text != null) {
            intent.putExtra(Intent.EXTRA_TEXT, text);
        }
        if (title != null) {
            intent.putExtra(Intent.EXTRA_SUBJECT, title);
            intent.putExtra(Intent.EXTRA_TITLE, title);
        }
        if (!uris.isEmpty()) {
            ClipData clip = ClipData.newRawUri(title != null ? title : "", uris.get(0));
            for (int index = 1; index < uris.size(); index++) {
                clip.addItem(new ClipData.Item(uris.get(index)));
            }
            intent.setClipData(clip);
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        }

        // The chooser reports the chosen target to a receiver of this application.
        final Pending share = new Pending(callback, activity.getApplicationContext());
        String action = activity.getPackageName() + ".FERROUI_SHARE_CHOSEN";
        share.receiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent chosen) {
                ComponentName component = chosen.getParcelableExtra(Intent.EXTRA_CHOSEN_COMPONENT);
                share.finish(RESULT_SHARED, component != null ? component.flattenToString() : null);
            }
        };
        IntentFilter filter = new IntentFilter(action);
        if (Build.VERSION.SDK_INT >= 33) {
            share.context.registerReceiver(share.receiver, filter, Context.RECEIVER_NOT_EXPORTED);
        } else {
            share.context.registerReceiver(share.receiver, filter);
        }
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= 31) {
            // The chooser fills in the chosen component.
            flags |= PendingIntent.FLAG_MUTABLE;
        }
        PendingIntent chosen = PendingIntent.getBroadcast(
                activity, REQUEST_CODE, new Intent(action).setPackage(activity.getPackageName()), flags);
        Intent chooser = Intent.createChooser(intent, title, chosen.getIntentSender());
        pending = share;
        try {
            activity.startActivityForResult(chooser, REQUEST_CODE);
        } catch (ActivityNotFoundException | SecurityException e) {
            pending = null;
            share.done = true;
            try {
                share.context.unregisterReceiver(share.receiver);
            } catch (IllegalArgumentException ignored) {
                // Not registered.
            }
            return String.valueOf(e.getMessage());
        }
        return null;
    }

    /**
     * The chooser closed ({@link Activity#onActivityResult}); answers whether the request was a
     * share. Without a chosen target soon after, the share was cancelled.
     */
    static boolean onActivityResult(int requestCode) {
        if (requestCode != REQUEST_CODE) {
            return false;
        }
        final Pending share = pending;
        if (share != null) {
            new Handler(Looper.getMainLooper()).postDelayed(
                    () -> share.finish(RESULT_CANCELLED, null), CHOSEN_GRACE_MILLIS);
        }
        return true;
    }
}
