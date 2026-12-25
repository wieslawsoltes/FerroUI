package org.ferroui.webview;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Rect;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewParent;
import android.webkit.WebView;
import android.widget.FrameLayout;
import org.ferroui.android.NativeCallback;

/**
 * The parent of the web view in the frame modes of the control (#1754): it stays attached to the
 * window and visible, so the web view keeps rendering, its input connection works and the
 * accessibility services reach its nodes, but it draws nothing on the screen. Each draw goes into
 * the hardware canvas of a {@link Surface} of a {@code SurfaceTexture} that FerroUI imports as a
 * GLES texture and shows in its own scene. The input of the control reaches the web view through
 * {@link #pointer} and {@link #key}; the input of the system passes through to the FerroUI view.
 */
final class FrameHost extends FrameLayout {
    // The kinds of a pointer event, as the native side numbers them (`android_frames.rs`).
    static final int POINTER_ENTERED = 0;
    static final int POINTER_EXITED = 1;
    static final int POINTER_MOVED = 2;
    static final int POINTER_PRESSED = 3;
    static final int POINTER_RELEASED = 4;
    static final int POINTER_WHEEL = 5;
    static final int POINTER_CANCELLED = 6;

    // The kinds of pointer.
    static final int DEVICE_MOUSE = 0;
    static final int DEVICE_TOUCH = 1;
    static final int DEVICE_PEN = 2;

    /** The call to the owner after a draw into the surface (`WebViewEngine`'s callback). */
    static final int FRAME_DRAWN = 20;

    private final WebView webView;
    private final long callback;
    private Surface surface;
    private boolean active;
    private boolean forwarding;
    private long downTime;
    private int pageWidth = 1;
    private int pageHeight = 1;

    FrameHost(Context context, WebView webView, long callback) {
        super(context);
        this.webView = webView;
        this.callback = callback;
        setWillNotDraw(false);
        // The page is a child of the window for the accessibility services, as in the embedded mode.
        setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_AUTO);
        addView(webView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }

    /** The surface the page is drawn into, or null to draw nothing. */
    void setSurface(Surface surface) {
        this.surface = surface;
        invalidate();
    }

    /** The current surface target, if any. */
    Surface currentSurface() {
        return surface;
    }

    /** Forces a fresh draw into the active frame surface (for resume / context recovery). */
    void forceInvalidate() {
        if (active) {
            invalidate();
            webView.invalidate();
        }
    }

    /** Shown, the page is drawn into the surface; hidden, nothing is drawn. */
    void setActive(boolean active) {
        this.active = active;
        setImportantForAccessibility(active
                ? View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
                : View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        if (active) {
            invalidate();
            webView.invalidate();
        }
    }

    /** The size of the page in pixels: the web view is laid out at it. */
    void setPageSize(int width, int height) {
        pageWidth = Math.max(1, width);
        pageHeight = Math.max(1, height);
        ViewGroup.LayoutParams params = getLayoutParams();
        if (params != null) {
            params.width = pageWidth;
            params.height = pageHeight;
            setLayoutParams(params);
        }
        requestLayout();
        invalidate();
    }

    /** The control hides the native view in the frame modes; this one stays visible and draws off screen. */
    @Override
    public void setVisibility(int visibility) {
        super.setVisibility(View.VISIBLE);
    }

    @Override
    protected void onMeasure(int widthMeasureSpec, int heightMeasureSpec) {
        super.onMeasure(
                MeasureSpec.makeMeasureSpec(pageWidth, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(pageHeight, MeasureSpec.EXACTLY));
    }

    @Override
    public void draw(Canvas canvas) {
        // Nothing on the screen: FerroUI shows the page from the surface.
        Surface target = surface;
        if (!active || target == null || !target.isValid()) {
            return;
        }
        Canvas page;
        try {
            page = target.lockHardwareCanvas();
        } catch (IllegalArgumentException | IllegalStateException e) {
            return;
        }
        try {
            super.draw(page);
        } finally {
            target.unlockCanvasAndPost(page);
        }
        NativeCallback.invoke(callback, FRAME_DRAWN, 0, 0, false, false, null, null);
    }

    @Override
    public void onDescendantInvalidated(View child, View target) {
        super.onDescendantInvalidated(child, target);
        // A change of the page draws the host again, which draws it into the surface.
        invalidate();
    }

    @Override
    @SuppressWarnings("deprecation")
    public ViewParent invalidateChildInParent(int[] location, Rect dirty) {
        invalidate();
        return super.invalidateChildInParent(location, dirty);
    }

    // The input of the system passes through to the FerroUI view below; the control forwards
    // its own input with the methods below.

    @Override
    public boolean dispatchTouchEvent(MotionEvent event) {
        return forwarding && super.dispatchTouchEvent(event);
    }

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent event) {
        return forwarding && super.dispatchGenericMotionEvent(event);
    }

    @Override
    public boolean dispatchHoverEvent(MotionEvent event) {
        return forwarding && super.dispatchHoverEvent(event);
    }

    /**
     * A pointer event of the control over the page: the position in pixels of the page, the
     * buttons as {@link MotionEvent} button states, the wheel in lines. Answers whether the page
     * handled it.
     */
    boolean pointer(int kind, int device, float x, float y, int buttons, float wheelX, float wheelY,
            float pressure, int metaState) {
        long now = SystemClock.uptimeMillis();
        boolean mouse = device == DEVICE_MOUSE;
        int source = mouse ? InputDevice.SOURCE_MOUSE
                : device == DEVICE_PEN ? InputDevice.SOURCE_STYLUS : InputDevice.SOURCE_TOUCHSCREEN;
        int toolType = mouse ? MotionEvent.TOOL_TYPE_MOUSE
                : device == DEVICE_PEN ? MotionEvent.TOOL_TYPE_STYLUS : MotionEvent.TOOL_TYPE_FINGER;
        int action;
        boolean generic = false;
        switch (kind) {
            case POINTER_PRESSED:
                action = MotionEvent.ACTION_DOWN;
                downTime = now;
                break;
            case POINTER_RELEASED:
                action = MotionEvent.ACTION_UP;
                break;
            case POINTER_CANCELLED:
                action = MotionEvent.ACTION_CANCEL;
                break;
            case POINTER_MOVED:
                if (mouse && buttons == 0) {
                    action = MotionEvent.ACTION_HOVER_MOVE;
                    generic = true;
                } else {
                    action = MotionEvent.ACTION_MOVE;
                }
                break;
            case POINTER_ENTERED:
                if (!mouse) {
                    return false;
                }
                action = MotionEvent.ACTION_HOVER_ENTER;
                generic = true;
                break;
            case POINTER_EXITED:
                if (!mouse) {
                    return false;
                }
                action = MotionEvent.ACTION_HOVER_EXIT;
                generic = true;
                break;
            case POINTER_WHEEL:
                action = MotionEvent.ACTION_SCROLL;
                generic = true;
                break;
            default:
                return false;
        }
        MotionEvent.PointerProperties[] properties = { new MotionEvent.PointerProperties() };
        properties[0].id = 0;
        properties[0].toolType = toolType;
        MotionEvent.PointerCoords[] coords = { new MotionEvent.PointerCoords() };
        coords[0].x = x;
        coords[0].y = y;
        coords[0].pressure = pressure;
        coords[0].size = 1;
        if (kind == POINTER_WHEEL) {
            coords[0].setAxisValue(MotionEvent.AXIS_VSCROLL, wheelY);
            coords[0].setAxisValue(MotionEvent.AXIS_HSCROLL, wheelX);
        }
        MotionEvent event = MotionEvent.obtain(
                generic ? now : downTime, now, action, 1, properties, coords, metaState,
                mouse ? buttons : 0, 1f, 1f, 0, 0, source, 0);
        forwarding = true;
        try {
            return generic ? super.dispatchGenericMotionEvent(event) : super.dispatchTouchEvent(event);
        } finally {
            forwarding = false;
            event.recycle();
        }
    }

    /** A key of the control while the page has the focus; answers whether the page handled it. */
    boolean key(boolean down, int keyCode, int metaState) {
        long now = SystemClock.uptimeMillis();
        int action = down ? KeyEvent.ACTION_DOWN : KeyEvent.ACTION_UP;
        KeyEvent event = new KeyEvent(now, now, action, keyCode, 0, metaState);
        return webView.dispatchKeyEvent(event);
    }

    /**
     * The control got or lost the focus. The view of the system keeps the focus of the window (a
     * move of it would end FerroUI's focus), so the page is told through the focus of the window.
     */
    void focus(boolean focused) {
        webView.dispatchWindowFocusChanged(focused);
    }
}
