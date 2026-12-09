package org.ferroui.android;

import android.app.AlertDialog;
import android.content.Context;
import android.content.DialogInterface;
import android.content.res.TypedArray;
import android.os.Build;
import android.view.View;
import android.widget.Button;

/**
 * The alert of the system for a text-only {@code ContentDialog} (#1864): an {@link AlertDialog}
 * with up to three buttons. The native side decides which button of the dialog each button of the
 * framework is; the chosen button ({@link DialogInterface#BUTTON_POSITIVE},
 * {@link DialogInterface#BUTTON_NEGATIVE} or {@link DialogInterface#BUTTON_NEUTRAL}) or the
 * dismissal goes back through {@link NativeCallback#invoke}: kind {@link #RESULT_BUTTON} with the
 * button as the value, or {@link #RESULT_DISMISSED}.
 */
final class FerroAlert {
    private FerroAlert() { }

    static final int RESULT_BUTTON = 1;
    static final int RESULT_DISMISSED = 2;

    /** The open alert, which {@link #dismiss} closes. */
    private static AlertDialog open;

    /**
     * Shows the alert; a button without a text is not shown. {@code disabled} has a bit for each
     * disabled button (1 positive, 2 negative, 4 neutral); {@code destructive} and
     * {@code preferred} name a button by its {@code DialogInterface} number, 0 for none.
     */
    static boolean show(
            View view, final long callback, String title, String message,
            String positive, String negative, String neutral,
            int disabled, int destructive, int preferred, boolean dark) {
        Context context = view.getContext();
        if (context == null || view.getWindowToken() == null) {
            return false;
        }
        dismiss();
        final boolean[] answered = new boolean[1];
        DialogInterface.OnClickListener clicked = (dialog, which) -> {
            answered[0] = true;
            NativeCallback.invoke(callback, RESULT_BUTTON, 0, which, false, false, null, null);
        };
        AlertDialog.Builder builder = new AlertDialog.Builder(context, dark
                ? android.R.style.Theme_DeviceDefault_Dialog_Alert
                : android.R.style.Theme_DeviceDefault_Light_Dialog_Alert);
        if (title != null) {
            builder.setTitle(title);
        }
        if (message != null) {
            builder.setMessage(message);
        }
        if (positive != null) {
            builder.setPositiveButton(positive, clicked);
        }
        if (negative != null) {
            builder.setNegativeButton(negative, clicked);
        }
        if (neutral != null) {
            builder.setNeutralButton(neutral, clicked);
        }
        builder.setOnDismissListener(dialog -> {
            if (open == dialog) {
                open = null;
            }
            if (!answered[0]) {
                NativeCallback.invoke(callback, RESULT_DISMISSED, 0, 0, false, false, null, null);
            }
        });
        AlertDialog alert = builder.create();
        open = alert;
        alert.show();

        style(alert, DialogInterface.BUTTON_POSITIVE, (disabled & 1) == 0, destructive, preferred);
        style(alert, DialogInterface.BUTTON_NEGATIVE, (disabled & 2) == 0, destructive, preferred);
        style(alert, DialogInterface.BUTTON_NEUTRAL, (disabled & 4) == 0, destructive, preferred);
        return true;
    }

    private static void style(AlertDialog alert, int which, boolean enabled, int destructive, int preferred) {
        Button button = alert.getButton(which);
        if (button == null || button.getVisibility() != View.VISIBLE) {
            return;
        }
        button.setEnabled(enabled);
        if (which == destructive && Build.VERSION.SDK_INT >= 26) {
            TypedArray attributes = alert.getContext().obtainStyledAttributes(new int[] { android.R.attr.colorError });
            try {
                if (attributes.hasValue(0)) {
                    button.setTextColor(attributes.getColor(0, 0));
                }
            } finally {
                attributes.recycle();
            }
        }
        if (which == preferred && enabled) {
            // Enter on a hardware keyboard presses it.
            button.setFocusable(true);
            button.requestFocus();
        }
    }

    /** Closes the open alert; its dismissal is reported. */
    static void dismiss() {
        AlertDialog alert = open;
        open = null;
        if (alert != null) {
            alert.dismiss();
        }
    }
}
