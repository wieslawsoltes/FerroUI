package org.ferroui.android;

import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URI;
import java.net.URLConnection;
import java.net.UnknownServiceException;

/**
 * One download of the bytes of an image over http or https, for the image fetcher of the native
 * side (platform/android_image_fetcher.rs). A worker thread of the native side calls
 * {@link #open}, then {@link #readChunk} until it answers null, then {@link #close};
 * {@link #cancel} is called from another thread and makes a connect or a read that is blocked
 * return.
 *
 * No method throws: an exception a call into Java leaves pending ends the native side, so each
 * method catches what its call throws, keeps the text for {@link #takeError} and answers with a
 * failure code or null. What a failure means is decided on the native side.
 */
final class ImageFetch {
    /** {@link #open}: the network failed before a status arrived. */
    static final int FAILED_NETWORK = -1;
    /** {@link #open}: the fetch is not allowed (cleartext refused, no permission, not http). */
    static final int FAILED_FORBIDDEN = -2;
    /** {@link #open}: {@link #cancel} was called. */
    static final int CANCELLED = -3;

    private static final int CHUNK_SIZE = 64 * 1024;

    private final String url;
    private final int connectTimeoutMillis;
    private final int readTimeoutMillis;
    private final byte[] buffer = new byte[CHUNK_SIZE];

    private volatile HttpURLConnection connection;
    private volatile boolean cancelled;
    private InputStream stream;
    private long contentLength = -1;
    private String error;

    ImageFetch(String url, int connectTimeoutMillis, int readTimeoutMillis) {
        this.url = url;
        this.connectTimeoutMillis = connectTimeoutMillis;
        this.readTimeoutMillis = readTimeoutMillis;
    }

    /**
     * Connects and reads the status line: the HTTP status code, or {@link #FAILED_NETWORK},
     * {@link #FAILED_FORBIDDEN} or {@link #CANCELLED}. The body is opened for a 2xx status.
     */
    int open() {
        try {
            URLConnection opened = new URI(url).toURL().openConnection();
            if (!(opened instanceof HttpURLConnection)) {
                error = "not an http or https URL";
                return FAILED_FORBIDDEN;
            }
            HttpURLConnection http = (HttpURLConnection) opened;
            http.setConnectTimeout(connectTimeoutMillis);
            http.setReadTimeout(readTimeoutMillis);
            http.setInstanceFollowRedirects(true);
            http.setRequestProperty("Accept", "image/*,*/*;q=0.8");
            connection = http;
            if (cancelled) {
                http.disconnect();
                return CANCELLED;
            }
            int status = http.getResponseCode();
            if (status >= 200 && status < 300) {
                contentLength = http.getContentLengthLong();
                stream = http.getInputStream();
            }
            return status;
        } catch (UnknownServiceException e) {
            // Plain http refused by the network security configuration of the application.
            failed(e);
            return cancelled ? CANCELLED : FAILED_FORBIDDEN;
        } catch (SecurityException e) {
            // The application does not hold android.permission.INTERNET.
            failed(e);
            return cancelled ? CANCELLED : FAILED_FORBIDDEN;
        } catch (Throwable e) {
            failed(e);
            return cancelled ? CANCELLED : FAILED_NETWORK;
        }
    }

    /** The length of the body the response declares, or -1. */
    long contentLength() {
        return contentLength;
    }

    /**
     * The next bytes of the body, or null at its end and on a failure ({@link #takeError} tells
     * which).
     */
    byte[] readChunk() {
        if (stream == null) {
            return null;
        }
        try {
            int read = stream.read(buffer);
            if (read < 0) {
                return null;
            }
            byte[] chunk = new byte[read];
            System.arraycopy(buffer, 0, chunk, 0, read);
            return chunk;
        } catch (Throwable e) {
            failed(e);
            return null;
        }
    }

    /** The text of the failure of the last call, or null; the text is forgotten. */
    String takeError() {
        String taken = error;
        error = null;
        return taken;
    }

    /** Stops the download from another thread: a blocked connect or read fails at once. */
    void cancel() {
        cancelled = true;
        HttpURLConnection http = connection;
        if (http != null) {
            try {
                http.disconnect();
            } catch (Throwable ignored) {
                // The connection is going away either way.
            }
        }
    }

    /** Releases the connection. */
    void close() {
        try {
            if (stream != null) {
                stream.close();
            }
        } catch (Throwable ignored) {
            // Nothing is read any more.
        }
        stream = null;
        HttpURLConnection http = connection;
        if (http != null) {
            try {
                http.disconnect();
            } catch (Throwable ignored) {
                // As above.
            }
        }
    }

    private void failed(Throwable exception) {
        error = String.valueOf(exception);
    }
}
