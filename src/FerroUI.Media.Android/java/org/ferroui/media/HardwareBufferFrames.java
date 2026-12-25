package org.ferroui.media;

import android.graphics.PixelFormat;
import android.hardware.HardwareBuffer;
import android.media.Image;
import android.media.ImageReader;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.view.Surface;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Zero-copy GPU frame source backed by {@link ImageReader} + {@link HardwareBuffer} (API 29+, #1754).
 *
 * <p>A producer draws into {@link #surface()} using a hardware-accelerated canvas
 * ({@code Surface.lockHardwareCanvas()}). Each acquired {@link AcquiredFrame} retains both its
 * {@link Image} slot and its {@link HardwareBuffer} until the GPU consumer finishes reading and
 * drops the frame lease, preventing buffer overwrite tearing and closing retired readers only after
 * their last in-flight frame retires.
 */
public final class HardwareBufferFrames {
    private static final int MAX_IMAGES = 6;
    private static final AtomicInteger LIVE_SOURCES = new AtomicInteger();
    private static final AtomicInteger LIVE_FRAMES = new AtomicInteger();

    private final AtomicBoolean pending = new AtomicBoolean();
    private final Handler main = new Handler(Looper.getMainLooper());
    private ReaderHolder current;
    private int width;
    private int height;
    private long sequence;
    private boolean closed;
    private boolean counted;

    /** Whether the Android API level supports GPU-sampled {@link ImageReader} hardware buffers. */
    public static boolean isSupported() {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q;
    }

    /** Count of live {@link HardwareBufferFrames} sources (for leak verification). */
    public static int liveSources() {
        return LIVE_SOURCES.get();
    }

    /** Count of currently acquired, unclosed {@link AcquiredFrame} leases (for leak verification). */
    public static int liveFrames() {
        return LIVE_FRAMES.get();
    }

    public HardwareBufferFrames(int width, int height) {
        if (!isSupported()) {
            throw new UnsupportedOperationException("HardwareBuffer ImageReader requires Android API 29+");
        }
        this.width = Math.max(1, width);
        this.height = Math.max(1, height);
        this.current = createReader(this.width, this.height);
        this.counted = true;
        LIVE_SOURCES.incrementAndGet();
    }

    private ReaderHolder createReader(int w, int h) {
        long usage = HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE | HardwareBuffer.USAGE_GPU_COLOR_OUTPUT;
        ImageReader reader = ImageReader.newInstance(w, h, PixelFormat.RGBA_8888, MAX_IMAGES, usage);
        ReaderHolder holder = new ReaderHolder(reader, w, h);
        reader.setOnImageAvailableListener(ignored -> pending.set(true), main);
        return holder;
    }

    /** Current producer {@link Surface}, or {@code null} after {@link #close()}. */
    public synchronized Surface surface() {
        return closed || current == null ? null : current.reader.getSurface();
    }

    /**
     * Resizes the backing {@link ImageReader}. Because an Android {@link ImageReader} has fixed
     * dimensions, a new reader is created and its {@link Surface} is returned whenever the size
     * changes; the previous reader closes automatically once its in-flight frames retire.
     *
     * @return the new {@link Surface} if resized, or {@code null} if unchanged or closed.
     */
    public synchronized Surface setSize(int width, int height) {
        if (closed) {
            return null;
        }
        int w = Math.max(1, width);
        int h = Math.max(1, height);
        if (current != null && this.width == w && this.height == h) {
            return null;
        }
        this.width = w;
        this.height = h;
        ReaderHolder old = this.current;
        this.current = createReader(w, h);
        if (old != null) {
            old.retire();
        }
        return this.current.reader.getSurface();
    }

    /** Whether a new frame is waiting in the active reader. */
    public synchronized boolean pending() {
        return pending.get() && !closed && current != null;
    }

    /**
     * Acquires the newest available GPU {@link HardwareBuffer} frame, dropping any superseded
     * queued images. Returns {@code null} if no frame is available or if {@link #MAX_IMAGES}
     * leases are still in flight (leaving {@link #pending()} set so the next tick retries).
     */
    public synchronized AcquiredFrame acquireLatest() {
        if (closed || current == null) {
            pending.set(false);
            return null;
        }
        ReaderHolder holder = current;
        Image image;
        try {
            image = holder.reader.acquireLatestImage();
        } catch (IllegalStateException full) {
            // All buffer slots are still leased by the GPU: retry after the next retirement poll.
            pending.set(true);
            return null;
        }
        if (image == null) {
            pending.set(false);
            return null;
        }
        pending.set(false);
        HardwareBuffer buffer = image.getHardwareBuffer();
        if (buffer == null) {
            image.close();
            return null;
        }
        int w = image.getWidth();
        int h = image.getHeight();
        long ts = Math.max(0L, image.getTimestamp());
        long seq = ++sequence;
        holder.onFrameAcquired();
        LIVE_FRAMES.incrementAndGet();
        return new AcquiredFrame(holder, image, buffer, w, h, seq, ts);
    }

    /** Closes this source and retires its active {@link ImageReader}. */
    public synchronized void close() {
        if (closed) {
            return;
        }
        closed = true;
        pending.set(false);
        ReaderHolder old = current;
        current = null;
        if (old != null) {
            old.retire();
        }
        if (counted) {
            counted = false;
            LIVE_SOURCES.decrementAndGet();
        }
    }

    private static final class ReaderHolder {
        final ImageReader reader;
        final int width;
        final int height;
        private int activeFrames;
        private boolean retired;
        private boolean closed;

        ReaderHolder(ImageReader reader, int width, int height) {
            this.reader = reader;
            this.width = width;
            this.height = height;
        }

        synchronized void onFrameAcquired() {
            activeFrames++;
        }

        synchronized void onFrameClosed() {
            if (activeFrames > 0) {
                activeFrames--;
            }
            maybeClose();
        }

        synchronized void retire() {
            retired = true;
            reader.setOnImageAvailableListener(null, null);
            maybeClose();
        }

        private void maybeClose() {
            if (retired && activeFrames == 0 && !closed) {
                closed = true;
                reader.close();
            }
        }
    }

    /**
     * One leased {@link Image} + {@link HardwareBuffer} pair owned by a Rust {@code FrameLease}.
     * Thread-safe: {@link #close()} may run from the render/retirement thread.
     */
    public static final class AcquiredFrame {
        private final ReaderHolder holder;
        private Image image;
        private HardwareBuffer buffer;
        private final int width;
        private final int height;
        private final long sequence;
        private final long timestamp;
        private boolean closed;

        AcquiredFrame(
                ReaderHolder holder,
                Image image,
                HardwareBuffer buffer,
                int width,
                int height,
                long sequence,
                long timestamp) {
            this.holder = holder;
            this.image = image;
            this.buffer = buffer;
            this.width = width;
            this.height = height;
            this.sequence = sequence;
            this.timestamp = timestamp;
        }

        public synchronized HardwareBuffer hardwareBuffer() {
            return buffer;
        }

        public int width() {
            return width;
        }

        public int height() {
            return height;
        }

        public long sequence() {
            return sequence;
        }

        public long timestamp() {
            return timestamp;
        }

        public synchronized void close() {
            if (closed) {
                return;
            }
            closed = true;
            HardwareBuffer hb = buffer;
            Image img = image;
            buffer = null;
            image = null;
            try {
                if (hb != null) {
                    hb.close();
                }
            } catch (RuntimeException ignored) {
                // Already closed or invalid during shutdown.
            }
            try {
                if (img != null) {
                    img.close();
                }
            } catch (RuntimeException ignored) {
                // Already closed or invalid during shutdown.
            }
            LIVE_FRAMES.decrementAndGet();
            holder.onFrameClosed();
        }
    }
}
