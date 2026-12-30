// Compiled with WebBox so the menu can use NSH's activity and file picker.
package com.longbridge.nsh;

import android.app.Activity;
import android.app.Dialog;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.provider.DocumentsContract;
import android.provider.MediaStore;
import android.view.GestureDetector;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.ViewGroup;
import android.view.Window;
import android.webkit.WebView;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.Toast;

import dev.kosumi.xen.VideoFile;
import org.json.JSONException;
import org.json.JSONTokener;

import java.io.IOException;
import java.util.concurrent.Executor;
import java.util.concurrent.Executors;

/** The page can suggest a clip, but only a tap in an Android dialog can save it. */
final class VideoMenu extends GestureDetector.SimpleOnGestureListener {
    private static final Executor worker = Executors.newSingleThreadExecutor();
    private static final Handler main = new Handler(Looper.getMainLooper());
    private static final String FOLDER = Environment.DIRECTORY_MOVIES + "/Xen";
    private static final String HELD_VIDEO = "window[Symbol.for('dev.kosumi.xen.video')]?.heldVideo()";
    private final WebView web;

    static GestureDetector detector(WebView web) {
        return new GestureDetector(web.getContext(), new VideoMenu(web));
    }

    private VideoMenu(WebView web) {
        this.web = web;
    }

    @Override public void onLongPress(MotionEvent event) {
        if (!web.isAttachedToWindow() || !web.hasWindowFocus()) return;
        String page = web.getUrl();
        if (page == null || !page.startsWith("https://x.com/")) return;
        web.evaluateJavascript(HELD_VIDEO, result -> {
            if (result == null || !result.startsWith("\"") || result.length() > 8192
                    || !web.isShown() || !web.hasWindowFocus() || !page.equals(web.getUrl())) return;
            try {
                String link = (String) new JSONTokener(result).nextValue();
                if (!VideoFile.supported(link)) {
                    toast(web.getContext(), "This video isn’t available to save.");
                    return;
                }
                Activity activity = SystemUi.activity(web.getContext());
                if (activity != null && !activity.isFinishing() && !activity.isDestroyed()) {
                    web.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
                    show(activity, page, link);
                }
            } catch (JSONException ignored) {
                // The document may have gone away during the gesture.
            }
        });
    }

    private int dp(int size) {
        return Math.round(web.getResources().getDisplayMetrics().density * size);
    }

    private void show(Activity activity, String page, String link) {
        Dialog dialog = new Dialog(activity);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        Window window = dialog.getWindow();
        SystemUi.matchSecure(web, window);
        window.setGravity(Gravity.BOTTOM);
        window.getAttributes().y = dp(12);
        window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        boolean dark = (activity.getResources().getConfiguration().uiMode
                & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        int ink = dark ? 0xffe7e9ea : 0xff0f1419;
        LinearLayout sheet = new LinearLayout(activity);
        sheet.setOrientation(LinearLayout.VERTICAL);
        sheet.setPadding(dp(16), dp(8), dp(16), dp(16));
        GradientDrawable surface = new GradientDrawable();
        surface.setColor(dark ? 0xff16181c : Color.WHITE);
        surface.setCornerRadius(dp(20));
        sheet.setBackground(surface);

        Button save = new Button(activity, null, android.R.attr.borderlessButtonStyle);
        save.setText("Save video");
        save.setAllCaps(false);
        save.setTextColor(ink);
        save.setTextSize(18);
        save.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
        Drawable icon = activity.getDrawable(android.R.drawable.stat_sys_download).mutate();
        icon.setTint(ink);
        save.setCompoundDrawablesRelativeWithIntrinsicBounds(icon, null, null, null);
        save.setCompoundDrawablePadding(dp(16));
        save.setOnClickListener(v -> {
            dialog.dismiss();
            if (web.isAttachedToWindow() && page.equals(web.getUrl())) save(activity, link);
            else toast(activity, "The page changed. Hold the video again.");
        });
        save.setMinimumHeight(dp(64));
        sheet.addView(save, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);

        Button cancel = new Button(activity, null, android.R.attr.borderlessButtonStyle);
        cancel.setText(android.R.string.cancel);
        cancel.setAllCaps(false);
        cancel.setTextColor(ink);
        cancel.setTextSize(16);
        GradientDrawable outline = new GradientDrawable();
        outline.setStroke(dp(1), dark ? 0xff536471 : 0xffcfd9de);
        outline.setCornerRadius(dp(24));
        cancel.setBackground(outline);
        cancel.setOnClickListener(v -> dialog.dismiss());
        cancel.setMinimumHeight(dp(48));
        sheet.addView(cancel, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        dialog.setContentView(sheet);
        dialog.setCanceledOnTouchOutside(true);
        window.setLayout(Math.min(web.getWidth() - dp(24), dp(480)), ViewGroup.LayoutParams.WRAP_CONTENT);
        dialog.show();
    }

    private static void save(Activity activity, String link) {
        String name = "Xen-" + System.currentTimeMillis() + ".mp4";
        Context app = activity.getApplicationContext();
        if (Build.VERSION.SDK_INT >= 29) {
            download(app, link, name, null);
            return;
        }
        // Before scoped storage, let the user choose a destination without
        // requesting permission to write the entire external storage volume.
        Intent pick = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType("video/mp4").putExtra(Intent.EXTRA_TITLE, name);
        Activities.start(activity, pick, (code, data, reason, message) -> {
            if (reason != null) {
                toast(app, "Couldn’t open the file picker.");
                return;
            }
            if (code != Activity.RESULT_OK) return;
            Uri file = data == null ? null : data.getData();
            if (file == null || !DocumentsContract.isDocumentUri(app, file)
                    || app.checkUriPermission(file, Process.myPid(), Process.myUid(),
                            Intent.FLAG_GRANT_WRITE_URI_PERMISSION) != PackageManager.PERMISSION_GRANTED) {
                toast(app, "Couldn’t write to that location.");
                return;
            }
            download(app, link, name, file);
        });
    }

    private static void download(Context app, String link, String name, Uri picked) {
        toast(app, "Saving video…");
        worker.execute(() -> {
            ContentResolver resolver = app.getContentResolver();
            Uri file = picked;
            try {
                ContentValues values = new ContentValues();
                if (file == null) {
                    values.put(MediaStore.Video.Media.DISPLAY_NAME, name);
                    values.put(MediaStore.Video.Media.MIME_TYPE, "video/mp4");
                    values.put(MediaStore.Video.Media.RELATIVE_PATH, FOLDER);
                    values.put(MediaStore.Video.Media.IS_PENDING, 1);
                    file = resolver.insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, values);
                    if (file == null) throw new IOException();
                }
                ParcelFileDescriptor descriptor = resolver.openFileDescriptor(file, "w");
                if (descriptor == null) throw new IOException();
                try (var out = new ParcelFileDescriptor.AutoCloseOutputStream(descriptor)) {
                    VideoFile.save(link, out);
                    // Commit the bytes before making the entry visible to the
                    // gallery. Picker providers can supply non-seekable pipes.
                    if (picked == null) out.getFD().sync();
                }
                if (picked == null) {
                    values.clear();
                    values.put(MediaStore.Video.Media.IS_PENDING, 0);
                    if (resolver.update(file, values, null, null) != 1) throw new IOException();
                }
                main.post(() -> toast(app, picked == null ? "Video saved to " + FOLDER : "Video saved"));
            } catch (IOException | RuntimeException failed) {
                if (file != null) {
                    try {
                        if (picked == null) resolver.delete(file, null, null);
                        else DocumentsContract.deleteDocument(resolver, file);
                    } catch (IOException | RuntimeException ignored) {
                        // Android eventually expires unpublished MediaStore entries.
                    }
                }
                main.post(() -> toast(app, "Couldn’t save video. Check your connection and storage."));
            }
        });
    }

    private static void toast(Context context, String text) {
        Toast.makeText(context, text, Toast.LENGTH_SHORT).show();
    }
}
