package org.ferroui.android;

import android.graphics.Rect;
import android.os.Build;
import android.util.SparseArray;
import android.view.View;
import android.view.ViewStructure;
import android.view.autofill.AutofillManager;
import android.view.autofill.AutofillValue;
import java.util.ArrayList;

/**
 * The autofill framework of the system for the text boxes of the framework, which draws them
 * itself: the fields of the active form as virtual children of a {@link FerroView}, the values the
 * autofill service fills in, and the notifications of {@link AutofillManager} (#1818). The native
 * side ({@code android_autofill.rs}) holds the forms; this class speaks to the system. Created
 * when a text box first takes part, on Android 8.0 (API 26) and later.
 */
final class FerroAutofill {
    /** {@code android.widget.EditText}: the class services expect of a text field. */
    private static final String TEXT_FIELD_CLASS = "android.widget.EditText";

    /** A virtual child, as the native side gives it during {@link #provideStructure}. */
    private static final class Field {
        final int id;
        final String hint;
        final int inputType;
        final String value;
        final boolean focused;
        final float left;
        final float top;
        final float right;
        final float bottom;

        Field(int id, String hint, int inputType, String value, boolean focused,
                float left, float top, float right, float bottom) {
            this.id = id;
            this.hint = hint;
            this.inputType = inputType;
            this.value = value;
            this.focused = focused;
            this.left = left;
            this.top = top;
            this.right = right;
            this.bottom = bottom;
        }
    }

    private final FerroView view;
    private final AutofillManager manager;
    private final ArrayList<Field> fields = new ArrayList<>();
    private String webDomain;

    FerroAutofill(FerroView view) {
        this.view = view;
        this.manager = view.getContext().getSystemService(AutofillManager.class);
        // The view describes its fields itself; the system asks for them only of an important
        // view.
        view.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_YES);
    }

    /** Whether the system has the autofill framework. */
    static boolean isSupported() {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.O;
    }

    /** The focus entered a virtual child; the bounds in device-independent pixels of the view. */
    void entered(int id, float left, float top, float right, float bottom) {
        if (manager != null) {
            manager.notifyViewEntered(view, id, screenBounds(left, top, right, bottom));
        }
    }

    void exited(int id) {
        if (manager != null) {
            manager.notifyViewExited(view, id);
        }
    }

    void valueChanged(int id, String value) {
        if (manager != null) {
            manager.notifyValueChanged(view, id, AutofillValue.forText(value));
        }
    }

    void commit() {
        if (manager != null) {
            manager.commit();
        }
    }

    void cancel() {
        if (manager != null) {
            manager.cancel();
        }
    }

    /** The bounds of a virtual child on the screen, in pixels, as the manager takes them. */
    private Rect screenBounds(float left, float top, float right, float bottom) {
        float density = view.getResources().getDisplayMetrics().density;
        int[] origin = new int[2];
        view.getLocationOnScreen(origin);
        return new Rect(
                origin[0] + Math.round(left * density),
                origin[1] + Math.round(top * density),
                origin[0] + Math.round(right * density),
                origin[1] + Math.round(bottom * density));
    }

    /** Called by the native side while it writes the structure. */
    void setWebDomain(String domain) {
        webDomain = domain;
    }

    /** Called by the native side while it writes the structure: one virtual child. */
    void addField(int id, String hint, int inputType, String value, boolean focused,
            float left, float top, float right, float bottom) {
        fields.add(new Field(id, hint, inputType, value, focused, left, top, right, bottom));
    }

    /** Writes the fields of the active form as the virtual children of the view's structure. */
    void provideStructure(ViewStructure structure) {
        fields.clear();
        webDomain = null;
        FerroView.nativeAutofillStructure(view.getNativeHandle(), this);
        if (webDomain != null) {
            structure.setWebDomain(webDomain);
        }
        if (fields.isEmpty()) {
            return;
        }
        float density = view.getResources().getDisplayMetrics().density;
        int index = structure.addChildCount(fields.size());
        for (Field field : fields) {
            ViewStructure child = structure.newChild(index++);
            child.setAutofillId(structure.getAutofillId(), field.id);
            child.setClassName(TEXT_FIELD_CLASS);
            child.setAutofillType(View.AUTOFILL_TYPE_TEXT);
            if (field.hint != null) {
                child.setAutofillHints(new String[] {field.hint});
            }
            child.setInputType(field.inputType);
            // What the user typed is personal data, never a constant of the application.
            child.setDataIsSensitive(true);
            if (field.value != null) {
                child.setAutofillValue(AutofillValue.forText(field.value));
                child.setText(field.value);
            }
            child.setVisibility(View.VISIBLE);
            child.setEnabled(true);
            child.setFocusable(true);
            child.setFocused(field.focused);
            int left = Math.round(field.left * density);
            int top = Math.round(field.top * density);
            child.setDimens(left, top, 0, 0,
                    Math.round(field.right * density) - left, Math.round(field.bottom * density) - top);
        }
        fields.clear();
    }

    /** Applies the values the autofill service chose. */
    void fill(SparseArray<AutofillValue> values) {
        for (int i = 0; i < values.size(); i++) {
            AutofillValue value = values.valueAt(i);
            if (value != null && value.isText()) {
                FerroView.nativeAutofillFill(view.getNativeHandle(), values.keyAt(i), value.getTextValue().toString());
            }
        }
    }
}
