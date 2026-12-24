package org.ferroui.android;

import android.content.Context;
import android.content.res.ColorStateList;
import android.content.res.TypedArray;
import android.graphics.Bitmap;
import android.graphics.drawable.BitmapDrawable;
import android.os.Build;
import android.view.ContextThemeWrapper;
import android.view.Gravity;
import android.view.Menu;
import android.view.MenuItem;
import android.view.SubMenu;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewParent;
import android.widget.FrameLayout;
import android.widget.PopupMenu;

import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * A menu of the framework as a {@link PopupMenu} of the system (#1860), anchored to a transparent
 * view placed over the anchor of the menu inside a {@link FerroView}. The native side adds the
 * entries, then shows it; a chosen item and the dismissal go back through
 * {@link NativeCallback#invoke}: kind {@link #RESULT_INVOKED} with the id of the item as the value,
 * then {@link #RESULT_CLOSED} once.
 */
final class FerroMenu {
    static final int RESULT_INVOKED = 1;
    static final int RESULT_CLOSED = 2;

    // The flags of an item, as the native side sets them (`android_platform_menu.rs`).
    static final int FLAG_ENABLED = 1;
    static final int FLAG_CHECKABLE = 2;
    static final int FLAG_CHECKED = 4;
    static final int FLAG_RADIO = 8;

    /** The menu that is open, which a new one replaces. */
    private static FerroMenu open;

    private final long callback;
    private final View anchor;
    private final PopupMenu popup;
    private final Context themed;
    /** The root menu and the sub-menus, by the index the native side uses (0 is the root). */
    private final List<Menu> menus = new ArrayList<>();
    /** The current group of each menu: a separator starts the next one. */
    private final List<Integer> groups = new ArrayList<>();
    /** Whether every item of a group of a menu is a radio item, by group. */
    private final Map<Integer, Boolean> radioGroups = new HashMap<>();
    private final Map<Integer, MenuItem> items = new HashMap<>();
    private int nextGroup = 1;
    private boolean closed;

    private FerroMenu(FerroView view, long callback, float left, float top, float right, float bottom,
            boolean dark) {
        this.callback = callback;
        Context context = view.getContext();
        float density = context.getResources().getDisplayMetrics().density;
        themed = new ContextThemeWrapper(context, dark
                ? android.R.style.Theme_DeviceDefault
                : android.R.style.Theme_DeviceDefault_Light);

        // A transparent view over the anchor, at least one pixel in each direction.
        anchor = new View(context);
        anchor.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        anchor.setFocusable(false);
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                Math.max(1, Math.round((right - left) * density)),
                Math.max(1, Math.round((bottom - top) * density)));
        params.leftMargin = Math.round(left * density);
        params.topMargin = Math.round(top * density);
        view.addView(anchor, params);

        popup = new PopupMenu(themed, anchor, Gravity.NO_GRAVITY);
        Menu root = popup.getMenu();
        if (Build.VERSION.SDK_INT >= 28) {
            root.setGroupDividerEnabled(true);
        }
        menus.add(root);
        groups.add(nextGroup++);
        popup.setOnMenuItemClickListener(item -> {
            if (item.hasSubMenu()) {
                return false;
            }
            NativeCallback.invoke(callback, RESULT_INVOKED, 0, item.getItemId(), false, false, null, null);
            return true;
        });
        popup.setOnDismissListener(menu -> close());
    }

    /** Starts a menu over the anchor (device-independent pixels of the view); null without a window. */
    static FerroMenu create(View view, long callback, float left, float top, float right, float bottom,
            boolean dark) {
        if (!(view instanceof FerroView) || view.getWindowToken() == null) {
            return null;
        }
        dismissOpen();
        return new FerroMenu((FerroView) view, callback, left, top, right, bottom, dark);
    }

    private static void dismissOpen() {
        FerroMenu menu = open;
        open = null;
        if (menu != null) {
            menu.dismiss();
        }
    }

    private int group(int menu) {
        return groups.get(menu);
    }

    /** Adds an item to the menu of the index; the shortcut is a character, 0 for none. */
    void addItem(int menu, int id, String text, int flags, int shortcut, int shortcutModifiers) {
        int group = group(menu);
        MenuItem item = menus.get(menu).add(group, id, Menu.NONE, text);
        apply(item, group, flags);
        if (shortcut != 0 && Build.VERSION.SDK_INT >= 26) {
            item.setAlphabeticShortcut((char) shortcut, shortcutModifiers);
        }
        items.put(id, item);
    }

    /** Adds a sub-menu to the menu of the index; answers the index of the sub-menu. */
    int addSubMenu(int menu, int id, String text, int flags) {
        int group = group(menu);
        SubMenu subMenu = menus.get(menu).addSubMenu(group, id, Menu.NONE, text);
        MenuItem item = subMenu.getItem();
        item.setEnabled((flags & FLAG_ENABLED) != 0);
        radioGroups.put(group, false);
        if (Build.VERSION.SDK_INT >= 28) {
            subMenu.setGroupDividerEnabled(true);
        }
        items.put(id, item);
        menus.add(subMenu);
        groups.add(nextGroup++);
        return menus.size() - 1;
    }

    /** Starts the next group of the menu of the index, which a divider separates (API 28). */
    void addSeparator(int menu) {
        groups.set(menu, nextGroup++);
    }

    private void apply(MenuItem item, int group, int flags) {
        item.setEnabled((flags & FLAG_ENABLED) != 0);
        boolean radio = (flags & FLAG_RADIO) != 0;
        if ((flags & FLAG_CHECKABLE) != 0 || radio) {
            item.setCheckable(true);
            item.setChecked((flags & FLAG_CHECKED) != 0);
        }
        Boolean allRadio = radioGroups.get(group);
        radioGroups.put(group, (allRadio == null || allRadio) && radio);
    }

    /** Sets the icon of an item: premultiplied RGBA pixels; a template is tinted as the menu text. */
    void setIcon(int id, int width, int height, byte[] pixels, boolean template) {
        MenuItem item = items.get(id);
        if (item == null || closed || pixels.length < width * height * 4) {
            return;
        }
        Bitmap bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
        bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(pixels, 0, width * height * 4));
        BitmapDrawable drawable = new BitmapDrawable(themed.getResources(), bitmap);
        item.setIcon(drawable);
        if (template && Build.VERSION.SDK_INT >= 26) {
            TypedArray attributes = themed.obtainStyledAttributes(new int[] { android.R.attr.textColorPrimary });
            try {
                ColorStateList tint = attributes.getColorStateList(0);
                if (tint != null) {
                    item.setIconTintList(tint);
                }
            } finally {
                attributes.recycle();
            }
        }
    }

    /** Shows the menu: radio groups are made exclusive and icons are shown (API 29). */
    boolean show() {
        for (Menu menu : menus) {
            for (Map.Entry<Integer, Boolean> entry : radioGroups.entrySet()) {
                if (entry.getValue()) {
                    // Exclusive marks keep the checked state set per item.
                    List<MenuItem> checked = new ArrayList<>();
                    for (int index = 0; index < menu.size(); index++) {
                        MenuItem item = menu.getItem(index);
                        if (item.getGroupId() == entry.getKey() && item.isChecked()) {
                            checked.add(item);
                        }
                    }
                    menu.setGroupCheckable(entry.getKey(), true, true);
                    for (MenuItem item : checked) {
                        item.setChecked(true);
                    }
                }
            }
        }
        if (Build.VERSION.SDK_INT >= 29) {
            popup.setForceShowIcon(true);
        }
        open = this;
        popup.show();
        return true;
    }

    /** Closes the menu; the dismissal reports it. */
    void dismiss() {
        if (open == this) {
            open = null;
        }
        popup.dismiss();
        close();
    }

    private void close() {
        if (closed) {
            return;
        }
        closed = true;
        if (open == this) {
            open = null;
        }
        ViewParent parent = anchor.getParent();
        if (parent instanceof ViewGroup) {
            ((ViewGroup) parent).removeView(anchor);
        }
        NativeCallback.invoke(callback, RESULT_CLOSED, 0, 0, false, false, null, null);
    }
}
