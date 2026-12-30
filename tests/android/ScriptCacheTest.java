package dev.kosumi.xen;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** Exercises cold starts and background refresh with synthetic CDN responses. */
public final class ScriptCacheTest {
    private static final String CDN = "https://abs.twimg.com/responsive-web/client-web/";
    private static final String MAIN = CDN + "main.1234abcd.js";
    private static final String NEXT = CDN + "main.a5678c12.js";
    private static final byte[] ONE = "var version = 1".getBytes();
    private static final byte[] TWO = "var version = 2".getBytes();
    private static final long HOUR = 3_600_000L;
    private final File directory;
    private final ArrayDeque<Runnable> background = new ArrayDeque<>();
    private final List<Reply> requests = new ArrayList<>();
    private boolean wifi = true;
    private Runnable onResponse = () -> {};
    private long now = 1000 * HOUR;
    private int status = 200;
    private byte[] response = ONE;
    private Map<String, String> overrides = Map.of();

    private ScriptCacheTest(Path parent) throws IOException {
        directory = Files.createTempDirectory(parent, "cache").toFile();
    }

    private final class Reply extends HttpURLConnection {
        private final Map<String, String> headers = new TreeMap<>(String.CASE_INSENSITIVE_ORDER);
        Reply(URL url) {
            super(url);
            headers.put("Content-Type", "application/javascript; charset=utf-8");
            headers.put("Cache-Control", "max-age=31536000, immutable");
            headers.put("Access-Control-Allow-Origin", "*");
            headers.put("Vary", "Origin, Accept-Encoding");
            headers.put("ETag", "\"public\"");
            headers.putAll(overrides);
        }
        @Override public int getResponseCode() {
            onResponse.run();
            return status;
        }
        @Override public String getHeaderField(String key) { return headers.get(key); }
        @Override public InputStream getInputStream() throws IOException {
            if (response == null) throw new IOException("offline");
            return new ByteArrayInputStream(response);
        }
        @Override public void connect() {}
        @Override public void disconnect() {}
        @Override public boolean usingProxy() { return false; }
    }

    private ScriptCache launch() {
        ScriptCache cache = new ScriptCache(directory, background::add, () -> wifi, () -> now, url -> {
            Reply reply = new Reply(url);
            requests.add(reply);
            return reply;
        });
        cache.start(true);
        return cache;
    }

    private void finish() {
        while (!background.isEmpty()) background.remove().run();
    }

    private static void check(boolean result, String why) {
        if (!result) throw new AssertionError(why);
    }

    private static void expect(ScriptCache cache, String url, byte[] wanted) {
        ScriptCache.Entry entry = cache.lookup(url, Collections.emptyMap());
        check(Arrays.equals(wanted, entry == null ? null : entry.bytes), "unexpected response for " + url);
    }

    private void reuse() {
        ScriptCache cache = launch();
        expect(cache, MAIN, null);
        expect(cache, MAIN, null);
        cache.ready();
        cache.ready();
        check(requests.isEmpty(), "opening Home waited for a second request");
        finish();
        check(requests.size() == 1, "duplicate warmup");
        Reply reply = requests.get(0);
        check(reply.getURL().toString().equals(MAIN) && !reply.getInstanceFollowRedirects()
                && reply.getRequestProperty("Cookie") == null && reply.getRequestProperty("Authorization") == null,
                "background download was not a separate, anonymous request");
        cache = launch();
        expect(cache, MAIN, ONE);
        expect(cache, NEXT, null);
        cache.ready();
        finish();
        check(requests.size() == 2 && requests.get(1).getURL().toString().equals(NEXT),
                "a new version must be fetched separately");
        now += 25 * HOUR;
        cache = launch();
        expect(cache, MAIN, ONE);
        cache.ready();
        check(requests.size() == 2, "refresh blocked the page");
        expect(launch(), MAIN, ONE);
        response = TWO;
        finish();
        check("\"public\"".equals(requests.get(2).getRequestProperty("If-None-Match")), "missing validator");
        expect(launch(), MAIN, TWO);
        expect(launch(), NEXT, ONE);
        now += 25 * HOUR;
        status = 304;
        response = null;
        cache = launch();
        expect(cache, MAIN, TWO);
        cache.ready();
        finish();
        cache = launch();
        expect(cache, MAIN, TWO);
        cache.ready();
        finish();
        check(requests.size() == 4, "304 failed to renew the entry");
    }

    private void homeScripts() {
        // A Home load can request well over a hundred distinct scripts. Together
        // these exceed the old 16 MiB budget, even with identical file sizes.
        List<String> scripts = new ArrayList<>(List.of(MAIN, CDN + "i18n/en.aff12345.js",
                CDN + "vendor.1234abcd.js", CDN + "bundle.HomeTimeline.7a65bbe0.js"));
        for (int i = scripts.size(); i < 120; i++) scripts.add(CDN + "chunk." + i + ".abc12345.js");
        response = new byte[192 * 1024];
        ScriptCache cache = launch();
        for (String url : scripts) {
            expect(cache, url, null);
            expect(cache, url, null);
        }
        check(requests.isEmpty(), "the page waited for a cache download");
        cache.ready();
        expect(cache, CDN + "afterHome.12345678.js", null);
        check(requests.isEmpty(), "Home readiness waited for downloads");
        finish();
        check(requests.size() == scripts.size(), "each distinct startup script should be fetched once");
        expect(cache, MAIN, null);

        // A different request order, including a late entry point, must work
        // on a metered launch even when the background checks are due.
        Collections.reverse(scripts);
        wifi = false;
        now += 25 * HOUR;
        cache = launch();
        for (String url : scripts) expect(cache, url, response);
        expect(cache, CDN + "afterHome.12345678.js", null);
        check(cache.lookup(MAIN, Map.of("Cache-Control", "no-cache")) == null,
                "an explicit reload must bypass the saved copy");
        cache.ready();
        finish();
        check(requests.size() == scripts.size(), "a refresh ran on a metered connection");
    }

    private void changedChunk() {
        List<String> unchanged = List.of(MAIN, CDN + "i18n/en.aff12345.js", CDN + "vendor.1234abcd.js");
        String previous = CDN + "bundle.HomeTimeline.7a65bbe0.js";
        String updated = CDN + "bundle.HomeTimeline.0b135fab.js";
        ScriptCache cache = launch();
        for (String url : unchanged) expect(cache, url, null);
        expect(cache, previous, null);
        cache.ready();
        finish();

        requests.clear();
        response = TWO;
        cache = launch();
        for (String url : unchanged) expect(cache, url, ONE);
        expect(cache, updated, null);
        cache.ready();
        finish();
        check(requests.size() == 1 && requests.get(0).getURL().toString().equals(updated),
                "only the new chunk version should download");
        cache = launch();
        expect(cache, updated, TWO);
        expect(cache, previous, ONE);
    }

    private void overlappingLoads() {
        ScriptCache cache = launch();
        expect(cache, MAIN, null);
        cache.ready();
        // The first batch is still queued when another Home load finishes.
        cache.start(true);
        expect(cache, MAIN, null);
        expect(cache, NEXT, null);
        cache.ready();
        finish();
        check(requests.size() == 2, "lost a new script or downloaded a duplicate across loads");
        cache = launch();
        expect(cache, MAIN, ONE);
        expect(cache, NEXT, ONE);
    }

    private void networkChange() {
        ScriptCache cache = launch();
        expect(cache, MAIN, null);
        expect(cache, NEXT, null);
        onResponse = () -> wifi = false;
        cache.ready();
        finish();
        check(requests.size() == 1, "warming continued after switching to a metered network");
    }

    private void bypass() {
        ScriptCache cache = launch();
        for (String url : List.of("https://x.com/home", "https://x.com/i/api/graphql/query/HomeTimeline",
                "https://x.com/i/flow/login", "https://pbs.twimg.com/media/pic.123abcde.js",
                MAIN + "?id=1", MAIN + "#extra", MAIN.replace("https:", "http:"),
                MAIN.replace("abs.twimg.com", "abs.twimg.com.invalid"),
                MAIN.replace("abs.twimg.com", "user@abs.twimg.com"),
                CDN + "main.js", CDN + "../main.12345678.js", CDN + "main.12345678.png")) {
            expect(cache, url, null);
        }
        for (String key : List.of("Cookie", "aUtHoRiZaTion", "Range", "If-None-Match", "Cache-Control",
                "Origin", "Sec-Fetch-Dest")) {
            check(cache.lookup(MAIN, Map.of(key, "unrelated")) == null, key + " was cached");
        }
        cache.ready();
        finish();
        cache.start(false);
        expect(cache, MAIN, null);
        cache.ready();
        finish();
        wifi = false;
        cache = launch();
        expect(cache, MAIN, null);
        cache.ready();
        finish();
        check(requests.isEmpty(), "non-public or metered request triggered a download");
    }

    private void failure() {
        ScriptCache cache = launch();
        expect(cache, MAIN, null);
        cache.ready();
        finish();
        now += 25 * HOUR;
        response = null;
        cache = launch();
        expect(cache, MAIN, ONE);
        cache.ready();
        finish();
        expect(launch(), MAIN, ONE);
        now += 7 * 24 * HOUR;
        expect(launch(), MAIN, null);
        response = TWO;
        overrides = Map.of("Cache-Control", "public, max-age=60", "Age", "55");
        cache = launch();
        expect(cache, MAIN, null);
        cache.ready();
        finish();
        now += 4000;
        expect(launch(), MAIN, TWO);
        now += 2000;
        expect(launch(), MAIN, null);
    }

    private void rejected() {
        for (int code : new int[]{206, 302, 304, 401, 404, 500}) {
            status = code;
            mustMiss();
        }
        status = 200;
        for (String h : List.of("Content-Type:text/html", "Content-Type:text/javascript; charset=utf-16",
                "Cache-Control:private, max-age=900",
                "Cache-Control:no-store, max-age=900", "Cache-Control:no-cache", "Vary:Cookie",
                "Access-Control-Allow-Origin:https://other.invalid", "Set-Cookie:example",
                "Content-Length:500", "Content-Range:bytes 0-5/30", "Cross-Origin-Resource-Policy:same-origin")) {
            String[] parts = h.split(":", 2);
            overrides = Map.of(parts[0], parts[1]);
            mustMiss();
        }
        overrides = Map.of();
        response = new byte[3 * 1024 * 1024 + 1];
        mustMiss();
    }

    private void mustMiss() {
        ScriptCache cache = launch();
        expect(cache, MAIN, null);
        cache.ready();
        finish();
        expect(launch(), MAIN, null);
    }

    private void damagedCopy() throws IOException {
        ScriptCache cache = launch();
        expect(cache, MAIN, null);
        cache.ready();
        finish();
        expect(launch(), MAIN, ONE);
        // Model damaged storage without assuming a particular filename or format.
        for (File saved : directory.listFiles()) {
            byte[] data = Files.readAllBytes(saved.toPath());
            data[data.length - 1] ^= 1;
            Files.write(saved.toPath(), data);
        }
        cache = launch();
        expect(cache, MAIN, null);
        cache.ready();
        finish();
        expect(launch(), MAIN, ONE);
    }

    private void storageBudget() {
        response = new byte[3 * 1024 * 1024];
        ScriptCache cache = launch();
        expect(cache, MAIN, null);
        for (int i = 0; i < 20; ++i) expect(cache, CDN + "old" + i + ".afabcde0.js", null);
        cache.ready();
        finish();
        cache = launch();
        expect(cache, MAIN, response);
        for (int i = 0; i < 20; ++i) expect(cache, CDN + "old" + i + ".afabcde0.js", response);

        // Keep this launch's entry script even if it predates every unused file.
        cache = launch();
        expect(cache, MAIN, response);
        expect(cache, NEXT, null);
        cache.ready();
        finish();
        long size = Arrays.stream(directory.listFiles()).mapToLong(File::length).sum();
        check(size <= 64 * 1024 * 1024, "old versions exceeded the disk budget");
        cache = launch();
        expect(cache, MAIN, response);
        expect(cache, NEXT, response);
    }

    public static void main(String[] args) throws IOException {
        Path root = Path.of(args[0]);
        new ScriptCacheTest(root).reuse();
        new ScriptCacheTest(root).homeScripts();
        new ScriptCacheTest(root).changedChunk();
        new ScriptCacheTest(root).overlappingLoads();
        new ScriptCacheTest(root).networkChange();
        new ScriptCacheTest(root).bypass();
        new ScriptCacheTest(root).failure();
        new ScriptCacheTest(root).rejected();
        new ScriptCacheTest(root).damagedCopy();
        new ScriptCacheTest(root).storageBudget();
        System.out.println("120-script Home, version changes, isolation, refresh, storage and failure checks passed.");
    }
}
