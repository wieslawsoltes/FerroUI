package org.ferroui.android;

import android.app.Activity;
import android.content.Context;
import android.os.Build;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.print.PageRange;
import android.print.PrintAttributes;
import android.print.PrintDocumentAdapter;
import android.print.PrintDocumentInfo;
import android.print.PrintJob;
import android.print.PrintManager;

import java.util.ArrayList;

/**
 * The document of a print job for the print UI of the system, for
 * platform/android_print_provider.rs. The system calls the adapter on the main thread; each call
 * goes to the native side through {@link NativeCallback#invoke} with the number of the native
 * callback of the job, which answers with {@link #layoutFinished}, {@link #writeFinished} and the
 * other methods below before it returns:
 *
 * - {@link #KIND_LAYOUT}: the attributes the user chose ({@link #describe(PrintAttributes)});
 * - {@link #KIND_WRITE}: the pages asked for ({@link #describe(PageRange[])}), with a descriptor
 *   duplicated from the destination that the native side writes the PDF to and closes;
 * - {@link #KIND_FINISH}: the state of the system's print job once the UI is done.
 *
 * When the native side no longer waits for the job, its callback reaches nothing and the layout or
 * write fails. No method throws into the system.
 */
final class FerroPrintAdapter extends PrintDocumentAdapter {
    static final int KIND_LAYOUT = 1;
    static final int KIND_WRITE = 2;
    static final int KIND_FINISH = 3;

    /** How often, and how many times, the state of the job is read after onFinish until it leaves CREATED. */
    private static final int FINISH_POLL_MILLIS = 100;
    private static final int FINISH_POLL_COUNT = 30;

    /** The media sizes of the system that a ticket's size is matched to. */
    private static final PrintAttributes.MediaSize[] MEDIA_SIZES = {
        PrintAttributes.MediaSize.ISO_A0, PrintAttributes.MediaSize.ISO_A1, PrintAttributes.MediaSize.ISO_A2,
        PrintAttributes.MediaSize.ISO_A3, PrintAttributes.MediaSize.ISO_A4, PrintAttributes.MediaSize.ISO_A5,
        PrintAttributes.MediaSize.ISO_A6, PrintAttributes.MediaSize.ISO_A7, PrintAttributes.MediaSize.ISO_A8,
        PrintAttributes.MediaSize.ISO_A9, PrintAttributes.MediaSize.ISO_A10,
        PrintAttributes.MediaSize.ISO_B4, PrintAttributes.MediaSize.ISO_B5,
        PrintAttributes.MediaSize.ISO_C4, PrintAttributes.MediaSize.ISO_C5, PrintAttributes.MediaSize.ISO_C6,
        PrintAttributes.MediaSize.JIS_B4, PrintAttributes.MediaSize.JIS_B5,
        PrintAttributes.MediaSize.NA_LETTER, PrintAttributes.MediaSize.NA_LEGAL,
        PrintAttributes.MediaSize.NA_TABLOID, PrintAttributes.MediaSize.NA_GOVT_LETTER,
        PrintAttributes.MediaSize.NA_INDEX_3X5, PrintAttributes.MediaSize.NA_INDEX_4X6,
        PrintAttributes.MediaSize.NA_INDEX_5X8, PrintAttributes.MediaSize.NA_JUNIOR_LEGAL,
    };

    /** The largest difference, in mils, at which a size is taken as a media size of the system (1 mm). */
    private static final int MEDIA_TOLERANCE_MILS = 40;

    private final long nativeCallback;
    private final String documentName;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private PrintJob printJob;
    private LayoutResultCallback layoutCallback;
    private WriteResultCallback writeCallback;
    private boolean finished;

    private FerroPrintAdapter(long nativeCallback, String documentName) {
        this.nativeCallback = nativeCallback;
        this.documentName = documentName;
    }

    /**
     * Opens the print UI of the system for a job, starting with the media size (upright, in mils;
     * 0 for the default of the printer), the orientation, the color mode and the duplex mode (0 for
     * the default). Null when the activity has no print service or the print could not start.
     */
    static FerroPrintAdapter print(Activity activity, String jobName, long nativeCallback, int widthMils,
            int heightMils, boolean landscape, int colorMode, int duplexMode) {
        try {
            PrintManager manager = (PrintManager) activity.getSystemService(Context.PRINT_SERVICE);
            if (manager == null) {
                return null;
            }
            String name = jobName.toLowerCase(java.util.Locale.ROOT).endsWith(".pdf") ? jobName : jobName + ".pdf";
            FerroPrintAdapter adapter = new FerroPrintAdapter(nativeCallback, name);
            PrintAttributes.Builder attributes = new PrintAttributes.Builder();
            PrintAttributes.MediaSize media = mediaSize(widthMils, heightMils);
            if (media != null) {
                attributes.setMediaSize(landscape ? media.asLandscape() : media.asPortrait());
            }
            if (colorMode == PrintAttributes.COLOR_MODE_COLOR || colorMode == PrintAttributes.COLOR_MODE_MONOCHROME) {
                attributes.setColorMode(colorMode);
            }
            if (duplexMode != 0 && Build.VERSION.SDK_INT >= 23) {
                attributes.setDuplexMode(duplexMode);
            }
            adapter.printJob = manager.print(jobName, adapter, attributes.build());
            return adapter;
        } catch (Throwable e) {
            return null;
        }
    }

    private static PrintAttributes.MediaSize mediaSize(int widthMils, int heightMils) {
        if (widthMils <= 0 || heightMils <= 0) {
            return null;
        }
        for (PrintAttributes.MediaSize media : MEDIA_SIZES) {
            if (Math.abs(media.getWidthMils() - widthMils) <= MEDIA_TOLERANCE_MILS
                    && Math.abs(media.getHeightMils() - heightMils) <= MEDIA_TOLERANCE_MILS) {
                return media;
            }
        }
        return null;
    }

    // ---- the calls of the system --------------------------------------------------------------

    @Override
    public void onLayout(PrintAttributes oldAttributes, PrintAttributes newAttributes,
            CancellationSignal cancellationSignal, LayoutResultCallback callback, Bundle extras) {
        if (cancellationSignal != null && cancellationSignal.isCanceled()) {
            callback.onLayoutCancelled();
            return;
        }
        layoutCallback = callback;
        String failure = "the print job has ended";
        try {
            if (NativeCallback.invoke(nativeCallback, KIND_LAYOUT, 0, 0, false, false, describe(newAttributes), null)) {
                failure = "the document was not laid out";
            }
        } catch (Throwable e) {
            failure = String.valueOf(e);
        }
        if (layoutCallback != null) {
            layoutCallback = null;
            callback.onLayoutFailed(failure);
        }
    }

    @Override
    public void onWrite(PageRange[] pages, ParcelFileDescriptor destination, CancellationSignal cancellationSignal,
            WriteResultCallback callback) {
        if (cancellationSignal != null && cancellationSignal.isCanceled()) {
            callback.onWriteCancelled();
            return;
        }
        int fd;
        try {
            fd = destination.dup().detachFd();
        } catch (Throwable e) {
            callback.onWriteFailed(String.valueOf(e));
            return;
        }
        writeCallback = callback;
        String failure = "the print job has ended";
        boolean taken = false;
        try {
            // The native side owns the descriptor once its callback runs.
            taken = NativeCallback.invoke(nativeCallback, KIND_WRITE, 0, fd, false, false, describe(pages), null);
            if (taken) {
                failure = "the document was not written";
            }
        } catch (Throwable e) {
            taken = true;
            failure = String.valueOf(e);
        }
        if (!taken) {
            try {
                ParcelFileDescriptor.adoptFd(fd).close();
            } catch (Throwable ignored) {
                // Nothing was written to it.
            }
        }
        if (writeCallback != null) {
            writeCallback = null;
            callback.onWriteFailed(failure);
        }
    }

    @Override
    public void onFinish() {
        pollFinish(0);
    }

    /** Reports the end of the job once the spooler has moved it out of CREATED, or after a while. */
    private void pollFinish(int attempt) {
        if (finished) {
            return;
        }
        int state = jobState();
        if (state == android.print.PrintJobInfo.STATE_CREATED && attempt < FINISH_POLL_COUNT) {
            handler.postDelayed(() -> pollFinish(attempt + 1), FINISH_POLL_MILLIS);
            return;
        }
        finished = true;
        try {
            NativeCallback.invoke(nativeCallback, KIND_FINISH, 0, state, false, false, null, null);
        } catch (Throwable ignored) {
            // The job is over either way.
        }
    }

    private int jobState() {
        try {
            return printJob == null ? 0 : printJob.getInfo().getState();
        } catch (Throwable e) {
            return 0;
        }
    }

    // ---- the answers of the native side -------------------------------------------------------

    void layoutFinished(int pageCount, boolean changed) {
        LayoutResultCallback callback = layoutCallback;
        layoutCallback = null;
        if (callback == null) {
            return;
        }
        try {
            PrintDocumentInfo info = new PrintDocumentInfo.Builder(documentName)
                    .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT)
                    .setPageCount(pageCount < 0 ? PrintDocumentInfo.PAGE_COUNT_UNKNOWN : pageCount)
                    .build();
            callback.onLayoutFinished(info, changed);
        } catch (Throwable e) {
            callback.onLayoutFailed(String.valueOf(e));
        }
    }

    void layoutFailed(String message) {
        LayoutResultCallback callback = layoutCallback;
        layoutCallback = null;
        if (callback != null) {
            callback.onLayoutFailed(message);
        }
    }

    void layoutCancelled() {
        LayoutResultCallback callback = layoutCallback;
        layoutCallback = null;
        if (callback != null) {
            callback.onLayoutCancelled();
        }
    }

    /** The pages written, as {@code start-end} pairs of 0-based pages separated by commas. */
    void writeFinished(String pages) {
        WriteResultCallback callback = writeCallback;
        writeCallback = null;
        if (callback == null) {
            return;
        }
        try {
            ArrayList<PageRange> ranges = new ArrayList<>();
            for (String part : pages.split(",")) {
                int dash = part.indexOf('-');
                if (dash > 0) {
                    ranges.add(new PageRange(Integer.parseInt(part.substring(0, dash).trim()),
                            Integer.parseInt(part.substring(dash + 1).trim())));
                }
            }
            callback.onWriteFinished(ranges.toArray(new PageRange[0]));
        } catch (Throwable e) {
            callback.onWriteFailed(String.valueOf(e));
        }
    }

    void writeFailed(String message) {
        WriteResultCallback callback = writeCallback;
        writeCallback = null;
        if (callback != null) {
            callback.onWriteFailed(message);
        }
    }

    void writeCancelled() {
        WriteResultCallback callback = writeCallback;
        writeCallback = null;
        if (callback != null) {
            callback.onWriteCancelled();
        }
    }

    /** Cancels the system's print job: the application canceled the job. */
    void cancelJob() {
        try {
            if (printJob != null && !printJob.isCancelled()) {
                printJob.cancel();
            }
        } catch (Throwable ignored) {
            // A job the spooler does not hold yet ends with the UI.
        }
    }

    // ---- descriptions -------------------------------------------------------------------------

    /**
     * {@code width height portrait left top right bottom hdpi vdpi color duplex}: the media size
     * in mils, 1 when it is portrait, the minimum margins in mils, the resolution, the color mode
     * and the duplex mode; 0 for what the attributes do not have.
     */
    private static String describe(PrintAttributes attributes) {
        PrintAttributes.MediaSize media = attributes.getMediaSize();
        PrintAttributes.Margins margins = attributes.getMinMargins();
        PrintAttributes.Resolution resolution = attributes.getResolution();
        int duplex = Build.VERSION.SDK_INT >= 23 ? attributes.getDuplexMode() : 0;
        StringBuilder text = new StringBuilder();
        if (media != null) {
            text.append(media.getWidthMils()).append(' ').append(media.getHeightMils()).append(' ')
                    .append(media.isPortrait() ? 1 : 0);
        } else {
            text.append("0 0 1");
        }
        if (margins != null) {
            text.append(' ').append(margins.getLeftMils()).append(' ').append(margins.getTopMils())
                    .append(' ').append(margins.getRightMils()).append(' ').append(margins.getBottomMils());
        } else {
            text.append(" 0 0 0 0");
        }
        if (resolution != null) {
            text.append(' ').append(resolution.getHorizontalDpi()).append(' ').append(resolution.getVerticalDpi());
        } else {
            text.append(" 0 0");
        }
        text.append(' ').append(attributes.getColorMode()).append(' ').append(duplex);
        return text.toString();
    }

    /** {@code start-end} pairs of 0-based pages separated by commas. */
    private static String describe(PageRange[] pages) {
        StringBuilder text = new StringBuilder();
        if (pages != null) {
            for (PageRange range : pages) {
                if (text.length() > 0) {
                    text.append(',');
                }
                text.append(range.getStart()).append('-').append(range.getEnd());
            }
        }
        return text.toString();
    }
}
