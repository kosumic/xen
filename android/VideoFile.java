package dev.kosumi.xen;

import java.io.DataInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.net.CookieHandler;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.regex.Pattern;

/** A single MP4 on X's video CDN. No WebView cookies, referrer or redirects. */
public final class VideoFile {
    private static final Pattern MP4 = Pattern.compile(
            "https://video\\.twimg\\.com/[a-zA-Z0-9_/-]+\\.mp4(?:\\?[a-zA-Z0-9_.~%&=+-]+)?");

    private VideoFile() {}

    public static boolean supported(String link) {
        return link != null && link.length() <= 4096 && MP4.matcher(link).matches();
    }

    public static void save(String link, OutputStream out) throws IOException {
        if (!supported(link) || CookieHandler.getDefault() != null) throw new IOException();
        HttpURLConnection http = (HttpURLConnection) new URL(link).openConnection();
        try {
            http.setInstanceFollowRedirects(false);
            http.setUseCaches(false);
            http.setConnectTimeout(10000);
            http.setReadTimeout(30000);
            http.setRequestProperty("Accept-Encoding", "identity");
            copy(http, out);
        } finally {
            http.disconnect();
        }
    }

    static void copy(HttpURLConnection http, OutputStream out) throws IOException {
        if (http.getResponseCode() != HttpURLConnection.HTTP_OK) throw new IOException();
        String type = http.getContentType();
        if (type == null || !type.split(";", 2)[0].trim().equalsIgnoreCase("video/mp4")) {
            throw new IOException();
        }
        long expected = http.getContentLengthLong();
        try (DataInputStream in = new DataInputStream(http.getInputStream())) {
            // Reject an error page, playlist or media fragment before writing.
            byte[] buffer = new byte[64 * 1024];
            in.readFully(buffer, 0, 12);
            if (buffer[4] != 'f' || buffer[5] != 't' || buffer[6] != 'y' || buffer[7] != 'p') {
                throw new IOException();
            }
            out.write(buffer, 0, 12);
            long bytes = 12;
            for (int n; (n = in.read(buffer)) != -1; ) {
                out.write(buffer, 0, n);
                bytes += n;
            }
            if (bytes == 12 || (expected >= 0 && bytes != expected)) throw new IOException();
        }
    }
}
