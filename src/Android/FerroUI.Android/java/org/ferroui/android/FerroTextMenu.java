package org.ferroui.android;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Rect;
import android.os.Build;
import android.view.ActionMode;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;
import java.util.List;

/**
 * The floating text toolbar of the system for a text control of the framework: the action mode
 * of a {@link FerroView}, anchored to the selection the native side gives, with the system's Cut,
 * Copy, Paste and Select All and the text actions of other applications ({@code PROCESS_TEXT}).
 * The framework keeps drawing the text, the selection and the handles (#1793).
 *
 * For an editable target a text action is started for a result from the activity of the
 * framework, and the text it returns replaces the selection (#1808); otherwise it is read-only.
 */
final class FerroTextMenu extends ActionMode.Callback2 {
    // The items, as the native side numbers them (`android_text_menu.rs`).
    private static final int ITEM_CUT = 1;
    private static final int ITEM_COPY = 2;
    private static final int ITEM_PASTE = 3;
    private static final int ITEM_SELECT_ALL = 4;
    // The order of the system's text toolbar.
    private static final int ORDER_PROCESS_TEXT = 100;

    private final FerroView view;
    private final Rect anchor = new Rect();
    private int items;
    private String selectedText;
    private ActionMode mode;

    FerroTextMenu(FerroView view) {
        this.view = view;
    }

    /** Starts the toolbar, or refreshes the open one; the anchor is in device-independent pixels. */
    boolean show(float left, float top, float right, float bottom, int items, String selectedText) {
        this.items = items;
        this.selectedText = selectedText;
        setAnchor(left, top, right, bottom);
        if (mode != null) {
            mode.invalidate();
            mode.invalidateContentRect();
            return true;
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
            return false;
        }
        mode = view.startActionMode(this, ActionMode.TYPE_FLOATING);
        return mode != null;
    }

    void update(float left, float top, float right, float bottom) {
        setAnchor(left, top, right, bottom);
        if (mode != null) {
            mode.invalidateContentRect();
        }
    }

    void hide() {
        if (mode != null) {
            mode.finish();
        }
    }

    private void setAnchor(float left, float top, float right, float bottom) {
        float density = view.getResources().getDisplayMetrics().density;
        anchor.set(
                Math.round(left * density),
                Math.round(top * density),
                Math.round(right * density),
                Math.round(bottom * density));
    }

    private static boolean has(int items, int item) {
        return (items & (1 << item)) != 0;
    }

    @Override
    public boolean onCreateActionMode(ActionMode mode, Menu menu) {
        return true;
    }

    @Override
    public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
        menu.clear();
        // The system's ids and titles, as the toolbar of a TextView shows them.
        if (has(items, ITEM_CUT)) {
            menu.add(Menu.NONE, android.R.id.cut, 1, android.R.string.cut)
                    .setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS);
        }
        if (has(items, ITEM_COPY)) {
            menu.add(Menu.NONE, android.R.id.copy, 2, android.R.string.copy)
                    .setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS);
        }
        if (has(items, ITEM_PASTE)) {
            menu.add(Menu.NONE, android.R.id.paste, 3, android.R.string.paste)
                    .setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS);
        }
        if (has(items, ITEM_SELECT_ALL)) {
            menu.add(Menu.NONE, android.R.id.selectAll, 4, android.R.string.selectAll)
                    .setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM);
        }
        addProcessTextItems(menu);
        return true;
    }

    /** The text actions of other applications for the selected text. */
    private void addProcessTextItems(Menu menu) {
        if (selectedText == null || selectedText.isEmpty() || Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
            return;
        }
        Context context = view.getContext();
        PackageManager packages = context.getPackageManager();
        Intent query = new Intent(Intent.ACTION_PROCESS_TEXT).setType("text/plain");
        List<ResolveInfo> activities = packages.queryIntentActivities(query, 0);
        int order = ORDER_PROCESS_TEXT;
        for (ResolveInfo activity : activities) {
            Intent intent = new Intent(Intent.ACTION_PROCESS_TEXT)
                    .setType("text/plain")
                    .setClassName(activity.activityInfo.packageName, activity.activityInfo.name);
            menu.add(Menu.NONE, Menu.NONE, order++, activity.loadLabel(packages))
                    .setIntent(intent)
                    .setShowAsAction(MenuItem.SHOW_AS_ACTION_NEVER);
        }
    }

    @Override
    public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
        Intent intent = item.getIntent();
        if (intent != null) {
            startProcessText(new Intent(intent).putExtra(Intent.EXTRA_PROCESS_TEXT, selectedText));
            mode.finish();
            return true;
        }
        int id = item.getItemId();
        int command = id == android.R.id.cut ? ITEM_CUT
                : id == android.R.id.copy ? ITEM_COPY
                : id == android.R.id.paste ? ITEM_PASTE
                : id == android.R.id.selectAll ? ITEM_SELECT_ALL
                : 0;
        if (command == 0) {
            return false;
        }
        nativeTextMenuItem(view.getNativeHandle(), command);
        // After Select All the toolbar stays, as a TextView's does; the native side shows it
        // again with the items of the new selection.
        if (command != ITEM_SELECT_ALL) {
            mode.finish();
        }
        return true;
    }

    /**
     * Starts a text action of another application: for a result when the native side gives a
     * request code (an editable target in an activity of the framework), read-only otherwise.
     */
    private void startProcessText(Intent intent) {
        Context context = view.getContext();
        int requestCode = context instanceof Activity ? nativeTextMenuProcessText(view.getNativeHandle()) : 0;
        try {
            if (requestCode != 0) {
                intent.putExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, false);
                ((Activity) context).startActivityForResult(intent, requestCode);
                return;
            }
            intent.putExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, true);
            if (!(context instanceof Activity)) {
                intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            }
            context.startActivity(intent);
        } catch (RuntimeException ignored) {
            // The other application is gone; the native side gives up a request that never
            // answers at the next one.
        }
    }

    @Override
    public void onDestroyActionMode(ActionMode mode) {
        this.mode = null;
        nativeTextMenuClosed(view.getNativeHandle());
    }

    @Override
    public void onGetContentRect(ActionMode mode, View view, Rect outRect) {
        outRect.set(anchor);
    }

    private static native void nativeTextMenuItem(long handle, int item);

    private static native void nativeTextMenuClosed(long handle);

    private static native int nativeTextMenuProcessText(long handle);
}
