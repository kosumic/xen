package dev.kosumi.xen;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.NetworkCapabilities;
import android.os.Process;
import android.webkit.ServiceWorkerClient;
import android.webkit.ServiceWorkerController;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.Executors;

/** One WebView owns Home. Its service worker can make the script requests itself. */
public final class HomeScripts {
    private static final String HOME = "https://x.com/home";
    private static volatile ScriptCache cache;

    private HomeScripts() {}

    // Called on the UI thread before constructing the first WebView.
    public static void install(Context context) {
        if (cache != null) return;
        try {
            Context app = context.getApplicationContext();
            cache = new ScriptCache(new File(app.getCacheDir(), "xen-scripts-v1"),
                    Executors.newSingleThreadExecutor(task -> new Thread(() -> {
                        Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND);
                        task.run();
                    }, "Xen script refresh")),
                    () -> unmetered(app), System::currentTimeMillis, url -> url.openConnection());
            ServiceWorkerController.getInstance().setServiceWorkerClient(new ServiceWorkerClient() {
                @Override public WebResourceResponse shouldInterceptRequest(WebResourceRequest request) {
                    return intercept(request);
                }
            });
        } catch (RuntimeException ignored) {
            // A missing cache directory or service worker must not prevent opening X.
        }
    }

    private static boolean unmetered(Context context) {
        ConnectivityManager cm = context.getSystemService(ConnectivityManager.class);
        if (cm == null || cm.isActiveNetworkMetered()) return false;
        NetworkCapabilities network = cm.getNetworkCapabilities(cm.getActiveNetwork());
        return network != null && network.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
                && network.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED);
    }

    public static void start(String url) {
        if (cache != null) cache.start(HOME.equals(url));
    }

    public static void ready(String url) {
        if (cache != null && HOME.equals(url)) cache.ready();
    }

    // Both Android callbacks run off the UI thread. Never start a download here.
    public static WebResourceResponse intercept(WebResourceRequest request) {
        ScriptCache current = cache;
        if (current == null || !current.loading()) return null;
        try {
            if (request.isForMainFrame()) {
                if (!HOME.equals(request.getUrl().toString())) current.start(false);
                return null;
            }
            if (request.isRedirect() || !"GET".equals(request.getMethod())) return null;
            String url = request.getUrl().toString();
            if (!url.startsWith(ScriptCache.PREFIX)) return null;
            ScriptCache.Entry hit = current.lookup(url, request.getRequestHeaders());
            if (hit == null) return null;
            Map<String, String> headers = new HashMap<>();
            headers.put("Access-Control-Allow-Origin", "*");
            headers.put("X-Content-Type-Options", "nosniff");
            headers.put("Cache-Control", "max-age=" + hit.remaining(System.currentTimeMillis()));
            if (!hit.etag.isEmpty()) headers.put("ETag", hit.etag);
            return new WebResourceResponse("application/javascript", "UTF-8", 200, "OK",
                    headers, new ByteArrayInputStream(hit.bytes));
        } catch (RuntimeException ignored) {
            return null;
        }
    }
}
