package org.ferroui.android;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/**
 * Takes the buttons of a notification that activate the application in the background
 * ({@link NotificationHelper}): no activity is shown, and the application is started when it does
 * not run. The manifest of the application declares it, not exported; without the declaration such
 * a button starts the activity as the others do.
 */
public final class NotificationReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        NotificationHelper.handleBackground(context, intent, goAsync());
    }
}
