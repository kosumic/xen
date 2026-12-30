package dev.kosumi.xen;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.Arrays;

/** The saved file must be a complete MP4 from the video CDN. No network access. */
public final class VideoFileTest {
    private static final String LINK = "https://video.twimg.com/amplify_video/123/vid/avc1/640x360/abc-123.mp4?tag=29";

    private static byte[] transfer(int status, String type, long length, byte[] body) throws IOException {
        HttpURLConnection response = new HttpURLConnection(new URL(LINK)) {
            @Override public int getResponseCode() { return status; }
            @Override public String getContentType() { return type; }
            @Override public long getContentLengthLong() { return length; }
            @Override public InputStream getInputStream() { return new ByteArrayInputStream(body); }
            @Override public void connect() {}
            @Override public void disconnect() {}
            @Override public boolean usingProxy() { return false; }
        };
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        VideoFile.copy(response, out);
        return out.toByteArray();
    }

    private static void reject(int status, String type, long length, byte[] body) {
        try {
            transfer(status, type, length, body);
            throw new AssertionError("Accepted a non-video or incomplete response");
        } catch (IOException expected) {}
    }

    public static void main(String[] args) throws IOException {
        if (!VideoFile.supported(LINK) ||
                !VideoFile.supported("https://video.twimg.com/ext_tw_video/987/vid/320x180/a_B.mp4")) {
            throw new AssertionError("Rejected a video link");
        }
        for (String url : new String[] {
                "https://video.twimg.com.example.com/a.mp4", "https://video.twimg.com@other.example/a.mp4",
                "https://video.twimg.com:8443/a.mp4", "http://video.twimg.com/a.mp4",
                "https://video.twimg.com/../a.mp4", "https://video.twimg.com/x.m3u8?name=a.mp4",
                "blob:https://x.com/test", "file:///a.mp4", "content://media/a.mp4", LINK + "\n"
        }) {
            if (VideoFile.supported(url)) throw new AssertionError("Accepted " + url);
        }
        byte[] clip = new byte[180003];
        byte[] header = {0,0,0,16,'f','t','y','p','i','s','o','m',0,0,0,1};
        System.arraycopy(header, 0, clip, 0, header.length);
        for (int i = header.length; i < clip.length; i++) clip[i] = (byte) i;
        for (long length : new long[]{clip.length, -1}) {
            if (!Arrays.equals(clip, transfer(200, "video/mp4", length, clip))) {
                throw new AssertionError("Changed clip bytes");
            }
        }
        reject(302, "video/mp4", clip.length, clip);
        reject(206, "video/mp4", clip.length, clip);
        reject(200, "text/html", clip.length, clip);
        reject(200, "video/mp4", clip.length + 1, clip);
        reject(200, "video/mp4", -1, "<html>Sign in</html>".getBytes());
        reject(200, "video/mp4", 0, new byte[0]);
        System.out.println("Video file checks passed");
    }
}
