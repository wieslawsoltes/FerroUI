package org.ferroui.android;

import android.app.DatePickerDialog;
import android.app.Dialog;
import android.app.TimePickerDialog;
import android.content.Context;
import android.view.ContextThemeWrapper;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewParent;
import android.widget.AdapterView;
import android.widget.ArrayAdapter;
import android.widget.DatePicker;
import android.widget.FrameLayout;
import android.widget.ListPopupWindow;
import android.widget.ListView;
import android.widget.PopupWindow;
import android.widget.TimePicker;

import java.util.Calendar;

/**
 * The pickers of the platform for the picker controls (#1853): {@link DatePickerDialog},
 * {@link TimePickerDialog}, and a {@link ListPopupWindow} anchored to a transparent view placed
 * over the control, as a {@code Spinner} shows its list. The results go to the native side through
 * {@link NativeCallback#invoke}; what they mean is decided there.
 */
final class FerroPickers {
    private FerroPickers() { }

    /** The picker was dismissed without a value. */
    static final int RESULT_DISMISSED = 0;
    /** A date: {@code number} is year * 10000 + month (1 to 12) * 100 + day. */
    static final int RESULT_DATE = 1;
    /** A time of day: {@code value} is the minutes since midnight. */
    static final int RESULT_TIME = 2;
    /** An item: {@code value} is its index. */
    static final int RESULT_ITEM = 3;

    /** The open dialog or popup, which {@link #dismiss} closes. */
    private static Dialog openDialog;
    private static ListPopupWindow openPopup;
    private static View openAnchor;

    private static Context themed(Context context, boolean dark) {
        return new ContextThemeWrapper(context, dark
                ? android.R.style.Theme_DeviceDefault
                : android.R.style.Theme_DeviceDefault_Light);
    }

    private static int dialogTheme(boolean dark) {
        return dark
                ? android.R.style.Theme_DeviceDefault_Dialog_Alert
                : android.R.style.Theme_DeviceDefault_Light_Dialog_Alert;
    }

    private static void send(long callback, int kind, long number, int value) {
        NativeCallback.invoke(callback, kind, number, value, false, false, null, null);
    }

    /** Milliseconds of the start of a day in the default time zone, which a date picker takes. */
    private static long dayMillis(int year, int month, int day) {
        Calendar calendar = Calendar.getInstance();
        calendar.clear();
        calendar.set(year, month - 1, day);
        return calendar.getTimeInMillis();
    }

    /**
     * Shows the date picker dialog with the date (month 1 to 12), the range (a year of 0 for no
     * bound) and the first day of the week (a {@link Calendar} day, 0 for the locale's).
     */
    static boolean showDatePicker(
            View view, final long callback, int year, int month, int day,
            int minYear, int minMonth, int minDay, int maxYear, int maxMonth, int maxDay,
            int firstDayOfWeek, boolean dark) {
        Context context = view.getContext();
        if (context == null) {
            return false;
        }
        dismiss();
        final boolean[] picked = new boolean[1];
        DatePickerDialog dialog = new DatePickerDialog(context, dialogTheme(dark),
                new DatePickerDialog.OnDateSetListener() {
                    @Override
                    public void onDateSet(DatePicker picker, int pickedYear, int pickedMonth, int pickedDay) {
                        picked[0] = true;
                        send(callback, RESULT_DATE, pickedYear * 10000L + (pickedMonth + 1) * 100L + pickedDay, 0);
                    }
                }, year, month - 1, day);
        DatePicker picker = dialog.getDatePicker();
        if (minYear > 0) {
            picker.setMinDate(dayMillis(minYear, minMonth, minDay));
        }
        if (maxYear > 0) {
            picker.setMaxDate(dayMillis(maxYear, maxMonth, maxDay));
        }
        if (firstDayOfWeek >= Calendar.SUNDAY && firstDayOfWeek <= Calendar.SATURDAY) {
            picker.setFirstDayOfWeek(firstDayOfWeek);
        }
        dialog.setOnDismissListener(d -> {
            if (openDialog == d) {
                openDialog = null;
            }
            if (!picked[0]) {
                send(callback, RESULT_DISMISSED, 0, 0);
            }
        });
        openDialog = dialog;
        dialog.show();
        return true;
    }

    /** Shows the time picker dialog with the time and the clock (24 hours or 12 with AM and PM). */
    static boolean showTimePicker(
            View view, final long callback, int hour, int minute, boolean is24Hour, boolean dark) {
        Context context = view.getContext();
        if (context == null) {
            return false;
        }
        dismiss();
        final boolean[] picked = new boolean[1];
        TimePickerDialog dialog = new TimePickerDialog(context, dialogTheme(dark),
                new TimePickerDialog.OnTimeSetListener() {
                    @Override
                    public void onTimeSet(TimePicker picker, int pickedHour, int pickedMinute) {
                        picked[0] = true;
                        send(callback, RESULT_TIME, 0, pickedHour * 60 + pickedMinute);
                    }
                }, hour, minute, is24Hour);
        dialog.setOnDismissListener(d -> {
            if (openDialog == d) {
                openDialog = null;
            }
            if (!picked[0]) {
                send(callback, RESULT_DISMISSED, 0, 0);
            }
        });
        openDialog = dialog;
        dialog.show();
        return true;
    }

    /**
     * Shows the list of items below the control, whose rectangle is given in device-independent
     * pixels of the view; {@code enabled} has a '1' for each item that can be picked. The anchor
     * is a child of the view (a {@link FrameLayout}), so the rectangle needs no offset.
     */
    static boolean showItemPicker(
            View view, final long callback, float left, float top, float right, float bottom,
            String[] texts, final String enabled, int selected, boolean dark) {
        Context context = view.getContext();
        if (!(view instanceof FrameLayout) || context == null || view.getWindowToken() == null) {
            return false;
        }
        dismiss();
        ViewGroup group = (ViewGroup) view;
        float density = context.getResources().getDisplayMetrics().density;
        int x = Math.round(left * density);
        int y = Math.round(top * density);
        int width = Math.max(1, Math.round((right - left) * density));
        int height = Math.max(1, Math.round((bottom - top) * density));

        // A transparent view over the control, which the popup is anchored to.
        final View anchor = new View(context);
        anchor.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        anchor.setFocusable(false);
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(width, height);
        params.leftMargin = x;
        params.topMargin = y;
        group.addView(anchor, params);

        Context themed = themed(context, dark);
        ArrayAdapter<String> adapter = new ArrayAdapter<String>(
                themed, android.R.layout.simple_list_item_single_choice, texts) {
            @Override
            public boolean areAllItemsEnabled() {
                return enabled.indexOf('0') < 0;
            }

            @Override
            public boolean isEnabled(int position) {
                return position < enabled.length() && enabled.charAt(position) == '1';
            }
        };

        final ListPopupWindow popup = new ListPopupWindow(themed);
        final boolean[] picked = new boolean[1];
        popup.setAdapter(adapter);
        popup.setAnchorView(anchor);
        popup.setModal(true);
        popup.setOnItemClickListener(new AdapterView.OnItemClickListener() {
            @Override
            public void onItemClick(AdapterView<?> list, View item, int position, long id) {
                picked[0] = true;
                send(callback, RESULT_ITEM, 0, position);
                popup.dismiss();
            }
        });
        popup.setOnDismissListener(new PopupWindow.OnDismissListener() {
            @Override
            public void onDismiss() {
                ViewParent anchorParent = anchor.getParent();
                if (anchorParent instanceof ViewGroup) {
                    ((ViewGroup) anchorParent).removeView(anchor);
                }
                if (openPopup == popup) {
                    openPopup = null;
                    openAnchor = null;
                }
                if (!picked[0]) {
                    send(callback, RESULT_DISMISSED, 0, 0);
                }
            }
        });
        openPopup = popup;
        openAnchor = anchor;
        // The anchor is laid out before the popup measures against it.
        anchor.post(() -> {
            if (openPopup != popup) {
                return;
            }
            popup.show();
            ListView list = popup.getListView();
            if (list != null && selected >= 0 && selected < texts.length) {
                list.setChoiceMode(ListView.CHOICE_MODE_SINGLE);
                list.setItemChecked(selected, true);
                popup.setSelection(selected);
            }
        });
        return true;
    }

    /** Closes the open picker; its dismiss listener reports it. */
    static void dismiss() {
        Dialog dialog = openDialog;
        openDialog = null;
        if (dialog != null) {
            dialog.dismiss();
        }
        ListPopupWindow popup = openPopup;
        View anchor = openAnchor;
        openPopup = null;
        openAnchor = null;
        if (popup != null) {
            if (popup.isShowing()) {
                popup.dismiss();
            } else {
                // Not shown yet (the post is pending): only the anchor is there.
                popup.setOnDismissListener(null);
                ViewParent anchorParent = anchor != null ? anchor.getParent() : null;
                if (anchorParent instanceof ViewGroup) {
                    ((ViewGroup) anchorParent).removeView(anchor);
                }
            }
        }
    }
}
