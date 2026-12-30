package dev.kosumi.xen;

import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.CookieHandler;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLConnection;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.Executor;
import java.util.function.BooleanSupplier;
import java.util.function.LongSupplier;
import java.util.regex.Pattern;

/** Public, versioned JavaScript only. WebView is responsible for every cache miss. */
final class ScriptCache {
    static final String PREFIX = "https://abs.twimg.com/responsive-web/";
    private static final Pattern SCRIPT = Pattern.compile(Pattern.quote(PREFIX)
            + "client-web(?:-legacy)?/(?:i18n/)?[a-zA-Z0-9_~.-]+\\.[a-f0-9]{7,32}\\.js");
    private static final int MAX_SCRIPT = 3 * 1024 * 1024;
    private static final int MAX_TOTAL = 64 * 1024 * 1024;
    private static final long DAY = 86_400_000L;

    interface Connect {
        URLConnection open(URL url) throws IOException;
    }

    private final File directory;
    // HomeScripts provides a single background writer. Readers use complete,
    // atomically replaced files and never wait for a download.
    private final Executor worker;
    private final BooleanSupplier unmetered;
    private final LongSupplier clock;
    private final Connect connect;
    private volatile Load startup;

    private static final class Load {
        final Set<File> used = new HashSet<>();
        final Set<String> pending = new LinkedHashSet<>();
    }

    ScriptCache(File directory, Executor worker, BooleanSupplier unmetered,
                LongSupplier clock, Connect connect) {
        this.directory = directory;
        this.worker = worker;
        this.unmetered = unmetered;
        this.clock = clock;
        this.connect = connect;
    }

    synchronized void start(boolean home) {
        startup = home ? new Load() : null;
    }

    boolean loading() {
        return startup != null;
    }

    Entry lookup(String url, Map<String, String> headers) {
        Load load = startup;
        if (load == null || url.length() > 230 || url.contains("..")
                || !SCRIPT.matcher(url).matches() || !eligible(headers)) return null;
        synchronized (this) {
            if (startup != load) return null;
            load.used.add(file(url));
        }
        long now = clock.getAsLong();
        Entry hit = read(url, now);
        if (hit == null || hit.due(now)) {
            synchronized (this) {
                if (startup == load) load.pending.add(url);
            }
        }
        return hit;
    }

    private static boolean eligible(Map<String, String> headers) {
        for (Map.Entry<String, String> h : headers.entrySet()) {
            String key = h.getKey().toLowerCase(Locale.ROOT);
            if (key.startsWith("if-") || key.equals("authorization") || key.equals("proxy-authorization")
                    || key.equals("cookie") || key.equals("range") || key.equals("pragma")
                    || key.equals("cache-control")) return false;
            if (key.equals("origin") && !h.getValue().equals("https://x.com")) return false;
            if (key.equals("sec-fetch-dest") && !h.getValue().equals("script")) return false;
        }
        return true;
    }

    // Detach the whole Home load, including any late chunks, before queuing
    // work. A later launch can queue its own batch while this one finishes.
    void ready() {
        Load load;
        synchronized (this) {
            load = startup;
            startup = null;
        }
        if (load == null || load.pending.isEmpty()) return;
        worker.execute(() -> {
            Budget budget = null;
            for (String url : load.pending) {
                try {
                    if (!unmetered.getAsBoolean()) break;
                    long now = clock.getAsLong();
                    Entry old = read(url, now);
                    if (old != null && !old.due(now)) continue;
                    if (budget == null) budget = new Budget(directory, load.used);
                    refresh(url, old, budget);
                } catch (IOException | RuntimeException ignored) {
                    // One failed download must not prevent saving the rest.
                }
            }
        });
    }

    static final class Entry {
        final long saved, lifetime;
        final String etag;
        final byte[] bytes;

        Entry(long saved, long lifetime, String etag, byte[] bytes) {
            this.saved = saved;
            this.lifetime = lifetime;
            this.etag = etag;
            this.bytes = bytes;
        }

        boolean due(long now) {
            return now - saved >= Math.min(DAY, lifetime / 2);
        }

        long remaining(long now) {
            return Math.max(0, lifetime - (now - saved)) / 1000;
        }
    }

    private void refresh(String url, Entry old, Budget budget) throws IOException {
        // No page data or WebView headers are forwarded. Avoid any process-wide cookie jar.
        if (CookieHandler.getDefault() != null) return;
        HttpURLConnection http = (HttpURLConnection) connect.open(new URL(url));
        try {
            http.setInstanceFollowRedirects(false);
            http.setUseCaches(false);
            http.setConnectTimeout(6000);
            http.setReadTimeout(10000);
            http.setRequestProperty("Origin", "https://x.com");
            if (old != null && !old.etag.isEmpty()) http.setRequestProperty("If-None-Match", old.etag);
            int status = http.getResponseCode();
            boolean unchanged = status == 304 && old != null && !old.etag.isEmpty();
            if (!unchanged && status != 200) return;
            long lifetime = lifetime(http, unchanged ? old.lifetime : 0);
            String origin = http.getHeaderField("Access-Control-Allow-Origin");
            String etag = http.getHeaderField("ETag");
            if (etag == null) etag = unchanged ? old.etag : "";
            if (lifetime <= 0 || !safeTag(etag) || (origin != null && !"*".equals(origin))) {
                budget.remove(file(url));
                return;
            }
            byte[] bytes;
            if (unchanged) {
                if (!old.etag.equals(etag)) return;
                bytes = old.bytes;
            } else {
                if (!javascript(http.getContentType()) || origin == null) return;
                bytes = download(http);
                if (bytes == null) return;
            }
            store(url, new Entry(clock.getAsLong(), lifetime, etag, bytes), budget);
        } finally {
            http.disconnect();
        }
    }

    private static boolean javascript(String contentType) {
        if (contentType == null) return false;
        String[] parts = contentType.toLowerCase(Locale.ROOT).split(";");
        if (parts.length == 0) return false;
        String type = parts[0].trim();
        if (!type.equals("application/javascript") && !type.equals("text/javascript")) return false;
        for (int i = 1; i < parts.length; i++) {
            String parameter = parts[i].trim();
            if (parameter.startsWith("charset") && !parameter.matches("charset\\s*=\\s*\"?utf-8\"?")) return false;
        }
        return true;
    }

    private static boolean safeTag(String value) {
        return value.length() <= 256 && value.indexOf('\r') < 0 && value.indexOf('\n') < 0;
    }

    private static long lifetime(HttpURLConnection http, long previous) {
        if (http.getHeaderField("Set-Cookie") != null || http.getHeaderField("Content-Range") != null) return 0;
        String policy = http.getHeaderField("Cross-Origin-Resource-Policy");
        if (policy != null && !"cross-origin".equalsIgnoreCase(policy)) return 0;
        String vary = http.getHeaderField("Vary");
        if (vary != null) {
            for (String field : vary.split(",")) {
                if (!field.trim().equalsIgnoreCase("Accept-Encoding")
                        && !field.trim().equalsIgnoreCase("Origin")) return 0;
            }
        }
        String control = http.getHeaderField("Cache-Control");
        long seconds = previous / 1000;
        if (control != null) {
            for (String part : control.toLowerCase(Locale.ROOT).split(",")) {
                String[] kv = part.trim().split("=", 2);
                String name = kv[0].trim();
                if (name.equals("no-store") || name.equals("no-cache") || name.equals("private")) return 0;
                if (name.equals("max-age") && kv.length == 2) seconds = Long.parseLong(kv[1].trim());
            }
        }
        long age = http.getHeaderFieldLong("Age", 0);
        if (age < 0 || seconds <= age) return 0;
        return Math.min(7 * DAY / 1000, seconds - age) * 1000;
    }

    private static byte[] download(HttpURLConnection http) throws IOException {
        // Android transparently decompresses gzip and removes its wire length.
        long expected = http.getContentLengthLong();
        if (expected == 0 || expected > MAX_SCRIPT || http.getContentEncoding() != null) return null;
        try (InputStream stream = http.getInputStream()) {
            ByteArrayOutputStream body = new ByteArrayOutputStream(expected > 0 ? (int) expected : 8192);
            byte[] buffer = new byte[16384];
            int n;
            while ((n = stream.read(buffer)) != -1) {
                if (body.size() + n > MAX_SCRIPT) return null;
                body.write(buffer, 0, n);
            }
            if (body.size() == 0 || (expected != -1 && expected != body.size())) return null;
            return body.toByteArray();
        }
    }

    private File file(String url) {
        // The accepted path alphabet excludes '!'. Keep each directory and version distinct.
        return new File(directory, url.substring(PREFIX.length()).replace('/', '!'));
    }

    private static byte[] digest(byte[] bytes) {
        try {
            return MessageDigest.getInstance("SHA-256").digest(bytes);
        } catch (NoSuchAlgorithmException impossible) {
            throw new AssertionError(impossible);
        }
    }

    private Entry read(String url, long now) {
        try (DataInputStream in = new DataInputStream(new BufferedInputStream(new FileInputStream(file(url))))) {
            long saved = in.readLong();
            long lifetime = in.readLong();
            if (saved > now || lifetime <= 0 || lifetime > 7 * DAY || now - saved >= lifetime) return null;
            String etag = in.readUTF();
            int length = in.readInt();
            if (!safeTag(etag) || length <= 0 || length > MAX_SCRIPT) return null;
            byte[] checksum = new byte[32];
            byte[] body = new byte[length];
            in.readFully(checksum);
            in.readFully(body);
            if (in.read() != -1 || !MessageDigest.isEqual(digest(body), checksum)) return null;
            return new Entry(saved, lifetime, etag, body);
        } catch (IOException ignored) {
            return null;
        }
    }

    // Count the directory once per batch, not once per script. Prefer the
    // files Home actually used over obsolete versions, regardless of age.
    private static final class Budget {
        private final List<File> unused = new ArrayList<>();
        private long total;

        Budget(File directory, Set<File> used) throws IOException {
            Files.createDirectories(directory.toPath());
            Files.deleteIfExists(new File(directory, ".pending").toPath());
            File[] files = directory.listFiles();
            if (files == null) throw new IOException("Cannot list the script cache");
            for (File file : files) {
                total += file.length();
                if (!used.contains(file)) unused.add(file);
            }
            unused.sort(Comparator.comparingLong(File::lastModified).reversed());
        }

        void remove(File file) throws IOException {
            long length = file.length();
            if (Files.deleteIfExists(file.toPath())) total -= length;
        }

        void publish(File pending, File destination) throws IOException {
            long growth = pending.length() - destination.length();
            while (total + growth > MAX_TOTAL && !unused.isEmpty()) {
                remove(unused.remove(unused.size() - 1));
            }
            if (total + growth > MAX_TOTAL) return;
            Files.move(pending.toPath(), destination.toPath(),
                    StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
            total += growth;
        }
    }

    private void store(String url, Entry entry, Budget budget) throws IOException {
        File destination = file(url);
        File pending = new File(directory, ".pending");
        try {
            try (DataOutputStream out = new DataOutputStream(new FileOutputStream(pending))) {
                out.writeLong(entry.saved);
                out.writeLong(entry.lifetime);
                out.writeUTF(entry.etag);
                out.writeInt(entry.bytes.length);
                out.write(digest(entry.bytes));
                out.write(entry.bytes);
            }
            budget.publish(pending, destination);
        } finally {
            Files.deleteIfExists(pending.toPath());
        }
    }
}
