package org.ferroui.android;

import android.content.Context;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Rect;
import android.os.Build;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewTreeObserver;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.widget.FrameLayout;

/**
 * Shows content of the framework in the view hierarchy: a frame layout over the surface view the
 * framework renders to.
 *
 * The class forwards what the system tells a view to the native side, which holds the logic. An
 * application that embeds the framework in a layout of its own creates the view with its context;
 * an activity of the framework ({@link FerroActivity}) creates it by itself.
 */
public final class FerroView extends FrameLayout implements ViewTreeObserver.OnGlobalLayoutListener {
    // What the native side answers a motion event with: the result of the helper (none, false,
    // true) and whether the base class is called too.
    private static final int RESULT_MASK = 3;
    private static final int RESULT_NONE = 0;
    private static final int RESULT_TRUE = 2;
    private static final int CALL_BASE = 4;

    private long nativeHandle;
    private final int[] location = new int[2];
    private final int[] singlePointerScratch = new int[2];
    private final float[] singleValueScratch = new float[4];

    public FerroView(Context context) {
        super(context);
        nativeHandle = nativeCreate(context);
        setBackgroundColor(Color.TRANSPARENT);
        sendConfigurationChanged(getResources().getConfiguration());
    }

    /**
     * The handle of the native side of the view: what a host passes to {@code ferro_view_create}
     * of the C ABI ({@code FERRO_VIEW_ANDROID}) to show content in it.
     */
    public long getNativeHandle() {
        return nativeHandle;
    }

    /** Releases the native side of the view. The view cannot be used afterwards. */
    public void dispose() {
        long handle = nativeHandle;
        nativeHandle = 0;
        if (handle != 0) {
            nativeDispose(handle);
        }
    }

    void addGlobalLayoutListener() {
        getViewTreeObserver().addOnGlobalLayoutListener(this);
    }

    void removeGlobalLayoutListener() {
        getViewTreeObserver().removeOnGlobalLayoutListener(this);
    }

    @Override
    public void onGlobalLayout() {
        nativeGlobalLayout(nativeHandle);
    }

    @Override
    protected void onLayout(boolean changed, int left, int top, int right, int bottom) {
        super.onLayout(changed, left, top, right, bottom);
        // The conversions between the screen and the view, for accessibility bounds.
        getLocationOnScreen(location);
        nativeLocationOnScreen(nativeHandle, location[0], location[1]);
    }

    @Override
    protected void onAttachedToWindow() {
        sendConfigurationChanged(getResources().getConfiguration());

        super.onAttachedToWindow();
    }

    @Override
    public void onVisibilityAggregated(boolean isVisible) {
        super.onVisibilityAggregated(isVisible);
        nativeVisibilityChanged(nativeHandle, isVisible);
    }

    @Override
    protected void onVisibilityChanged(View changedView, int visibility) {
        super.onVisibilityChanged(changedView, visibility);
        // Called by the constructor of the base class as well, before the native side exists.
        nativeVisibilityChanged(nativeHandle, visibility == VISIBLE);
    }

    @Override
    protected void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        sendConfigurationChanged(newConfig != null ? newConfig : getResources().getConfiguration());
    }

    private void sendConfigurationChanged(Configuration config) {
        boolean night = config != null
                && (config.uiMode & Configuration.UI_MODE_NIGHT_YES) == Configuration.UI_MODE_NIGHT_YES;
        nativeConfigurationChanged(nativeHandle, config != null, night);
    }

    @Override
    protected boolean dispatchHoverEvent(MotionEvent e) {
        if (e == null) {
            return false;
        }
        int answer = forwardMotionEvent(e);
        boolean callBase = (answer & CALL_BASE) != 0;
        // The access helper tells assistive technology which virtual view is under the finger.
        callBase = FerroAccessHelper.nativeDispatchHoverEvent(nativeHandle, e.getAction(), e.getX(), e.getY())
                && callBase;
        boolean baseResult = callBase && super.dispatchHoverEvent(e);
        return (answer & RESULT_MASK) == RESULT_NONE ? baseResult : (answer & RESULT_MASK) == RESULT_TRUE;
    }

    @Override
    protected void onFocusChanged(boolean gainFocus, int direction, Rect previouslyFocusedRect) {
        super.onFocusChanged(gainFocus, direction, previouslyFocusedRect);
        FerroAccessHelper.nativeFocusChanged(nativeHandle, gainFocus);
    }

    @Override
    protected boolean dispatchGenericPointerEvent(MotionEvent e) {
        if (e == null) {
            return super.dispatchGenericPointerEvent(e);
        }
        int answer = forwardMotionEvent(e);
        boolean baseResult = (answer & CALL_BASE) != 0 && super.dispatchGenericPointerEvent(e);
        return (answer & RESULT_MASK) == RESULT_NONE ? baseResult : (answer & RESULT_MASK) == RESULT_TRUE;
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent e) {
        if (e == null) {
            return super.dispatchTouchEvent(e);
        }
        int answer = forwardMotionEvent(e);
        boolean baseResult = (answer & CALL_BASE) != 0 && super.dispatchTouchEvent(e);

        if ((answer & RESULT_MASK) == RESULT_TRUE) {
            // Request focus for this view
            requestFocus();
        }

        return (answer & RESULT_MASK) == RESULT_NONE ? baseResult : (answer & RESULT_MASK) == RESULT_TRUE;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo outAttrs) {
        return nativeCreateInputConnection(nativeHandle, outAttrs);
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        if (e == null) {
            return super.dispatchKeyEvent(e);
        }
        InputDevice device = e.getDevice();
        int answer = nativeKeyEvent(
                nativeHandle,
                e.getEventTime(),
                e.getAction(),
                e.getKeyCode(),
                e.getScanCode(),
                e.getUnicodeChar(),
                e.getRepeatCount(),
                e.isCtrlPressed(),
                e.isShiftPressed(),
                characters(e),
                device != null,
                device != null ? device.getSources() : 0,
                device != null ? device.getKeyboardType() : 0);
        boolean baseResult = (answer & CALL_BASE) != 0 && super.dispatchKeyEvent(e);
        return (answer & RESULT_MASK) == RESULT_NONE ? baseResult : (answer & RESULT_MASK) == RESULT_TRUE;
    }

    /** The characters of an event of several characters, which the system gives below API 29. */
    @SuppressWarnings("deprecation")
    private static String characters(KeyEvent e) {
        return Build.VERSION.SDK_INT < 29 ? e.getCharacters() : null;
    }

    /**
     * Copies what the native side reads of a motion event: the event is only valid during the call.
     * Per pointer: id and tool type, and x, y, pressure and orientation; for a move, the same four
     * values of every pointer at every position of the history.
     */
    private int forwardMotionEvent(MotionEvent e) {
        int actionMasked = e.getActionMasked();
        // From API 33 the system can reject only the pointer going up (an accidental contact such
        // as a palm): it is forwarded as the cancel of that one contact, and the other contacts
        // stay active. A real ACTION_CANCEL still carries every contact of the gesture.
        boolean canceledPointer = Build.VERSION.SDK_INT >= 33
                && actionMasked == MotionEvent.ACTION_POINTER_UP
                && (e.getFlags() & MotionEvent.FLAG_CANCELED) != 0;
        int pointerCount = canceledPointer ? 1 : e.getPointerCount();
        int historySize = actionMasked == MotionEvent.ACTION_MOVE ? e.getHistorySize() : 0;

        int[] pointers = pointerCount == 1 ? singlePointerScratch : new int[pointerCount * 2];
        float[] values = (pointerCount == 1 && historySize == 0)
                ? singleValueScratch
                : new float[pointerCount * 4 * (1 + historySize)];
        int at = 0;
        for (int index = 0; index < pointerCount; index++) {
            int sourceIndex = canceledPointer ? e.getActionIndex() : index;
            pointers[index * 2] = e.getPointerId(sourceIndex);
            pointers[index * 2 + 1] = e.getToolType(sourceIndex);
            values[at++] = e.getX(sourceIndex);
            values[at++] = e.getY(sourceIndex);
            values[at++] = e.getPressure(sourceIndex);
            values[at++] = e.getOrientation(sourceIndex);
        }
        for (int index = 0; index < pointerCount; index++) {
            for (int pos = 0; pos < historySize; pos++) {
                values[at++] = e.getHistoricalX(index, pos);
                values[at++] = e.getHistoricalY(index, pos);
                values[at++] = e.getHistoricalPressure(index, pos);
                values[at++] = e.getHistoricalOrientation(index, pos);
            }
        }

        return nativeMotionEvent(
                nativeHandle,
                e.getEventTime(),
                canceledPointer ? MotionEvent.ACTION_CANCEL : actionMasked,
                canceledPointer ? 0 : e.getActionIndex(),
                e.getMetaState(),
                e.getButtonState(),
                e.getActionButton(),
                historySize,
                pointers,
                values,
                e.getAxisValue(MotionEvent.AXIS_HSCROLL),
                e.getAxisValue(MotionEvent.AXIS_VSCROLL));
    }

    private FerroTextMenu textMenu;

    /**
     * Shows the system's floating text toolbar for the selection of a text control of the
     * framework (#1793): the anchor in device-independent pixels of the view, the items as bits.
     */
    public boolean showTextMenu(float left, float top, float right, float bottom, int items, String selectedText) {
        if (textMenu == null) {
            textMenu = new FerroTextMenu(this);
        }
        return textMenu.show(left, top, right, bottom, items, selectedText);
    }

    /** Moves the open text toolbar to a new anchor. */
    public void updateTextMenu(float left, float top, float right, float bottom) {
        if (textMenu != null) {
            textMenu.update(left, top, right, bottom);
        }
    }

    /** Ends the open text toolbar. */
    public void hideTextMenu() {
        if (textMenu != null) {
            textMenu.hide();
        }
    }

    private TextMagnifier magnifier;

    /**
     * Shows the system's magnifier over the text at a dragged selection or caret handle of the
     * framework, or moves it there (#1794): the position in device-independent pixels of the
     * view. From API 28; nothing below.
     */
    public void showMagnifier(float x, float y) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            return;
        }
        if (magnifier == null) {
            magnifier = new TextMagnifier(this);
        }
        float density = getResources().getDisplayMetrics().density;
        magnifier.show(x * density, y * density);
    }

    /** Hides the magnifier (the drag ended). */
    public void hideMagnifier() {
        if (magnifier != null) {
            magnifier.dismiss();
            magnifier = null;
        }
    }

    /**
     * {@code android.widget.Magnifier} on the surface view the framework renders to, whose
     * content it copies (a magnifier of the frame layout would copy the window without it). Only
     * loaded from API 28.
     */
    private static final class TextMagnifier {
        private final View target;
        private final android.widget.Magnifier magnifier;

        TextMagnifier(FerroView view) {
            View surface = view;
            for (int i = 0; i < view.getChildCount(); i++) {
                if (view.getChildAt(i) instanceof android.view.SurfaceView) {
                    surface = view.getChildAt(i);
                    break;
                }
            }
            target = surface;
            magnifier = create(surface);
        }

        @SuppressWarnings("deprecation")
        private static android.widget.Magnifier create(View target) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                return new android.widget.Magnifier.Builder(target).build();
            }
            return new android.widget.Magnifier(target);
        }

        /** The position in pixels of the frame layout. */
        void show(float x, float y) {
            magnifier.show(x - target.getLeft(), y - target.getTop());
        }

        void dismiss() {
            magnifier.dismiss();
        }
    }

    private native long nativeCreate(Context context);

    private static native void nativeDispose(long handle);

    private static native void nativeGlobalLayout(long handle);

    private static native void nativeLocationOnScreen(long handle, int x, int y);

    private static native void nativeVisibilityChanged(long handle, boolean isVisible);

    private static native void nativeConfigurationChanged(long handle, boolean hasConfiguration, boolean night);

    private static native InputConnection nativeCreateInputConnection(long handle, EditorInfo outAttrs);

    private static native int nativeKeyEvent(
            long handle,
            long eventTime,
            int action,
            int keyCode,
            int scanCode,
            int unicodeChar,
            int repeatCount,
            boolean isCtrlPressed,
            boolean isShiftPressed,
            String characters,
            boolean hasDevice,
            int deviceSources,
            int deviceKeyboardType);

    private static native int nativeMotionEvent(
            long handle,
            long eventTime,
            int actionMasked,
            int actionIndex,
            int metaState,
            int buttonState,
            int actionButton,
            int historySize,
            int[] pointers,
            float[] values,
            float hscroll,
            float vscroll);
}
