package org.takudown.app;

import android.graphics.*;
import android.net.Uri;
import android.os.*;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import android.webkit.*;
import android.widget.*;
import java.util.*;
import java.util.regex.Pattern;
import org.json.*;

final class Capture extends LinearLayout {
    private final MainActivity app;
    private final WebView web;
    private final EditText address;
    private final Button results;
    private final String inspector;
    private final Set<String> seen = new HashSet<>();
    private final Handler main = new Handler(Looper.getMainLooper());
    private boolean disposed;
    private static final Pattern FILE =
        Pattern.compile("(?i)\\.(m3u8|mpd|mp4|m4s|flv|mkv|webm|mov|avi|m4v|m4a|mp3|flac|wav|aac|ogg|opus|apk|"
                        + "zip|iso|tar|gz|7z|rar|pdf|epub|torrent|png|jpg|jpeg|webp|gif|avif)$");
    static boolean valid(String s) {
        if (s == null || s.length() > 32768)
            return false;
        Uri u = Uri.parse(s);
        return ("https".equals(u.getScheme()) || "http".equals(u.getScheme())) && u.getHost() != null
            && u.getUserInfo() == null;
    }
    @SuppressWarnings("SetJavaScriptEnabled")
    Capture(MainActivity owner, String url) throws java.io.IOException {
        super(owner);
        app = owner;
        inspector = Storage.asset(owner, "inspect.js");
        setBackgroundColor(Color.WHITE);
        setOrientation(VERTICAL);
        LinearLayout bar = new LinearLayout(owner);
        Button exit = button("关闭");
        bar.addView(exit);
        address = new EditText(owner);
        address.setTextSize(13);
        address.setSingleLine();
        address.setImeOptions(EditorInfo.IME_ACTION_GO);
        address.setInputType(
            android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_VARIATION_URI);
        bar.addView(address, new LayoutParams(0, -2, 1));
        Button refresh = button("刷新");
        bar.addView(refresh);
        addView(bar);
        web = new WebView(owner);
        addView(web, new LayoutParams(-1, 0, 1));
        LinearLayout bottom = new LinearLayout(owner);
        Button parse = button("解析此页");
        results = button("查看资源 (0)");
        bottom.addView(parse, new LayoutParams(0, -2, 1));
        bottom.addView(results, new LayoutParams(0, -2, 1));
        addView(bottom);
        exit.setOnClickListener(v -> app.closeCapture());
        refresh.setOnClickListener(v -> web.reload());
        results.setOnClickListener(v -> app.closeCapture());
        parse.setOnClickListener(v -> {
            found(web.getUrl(), "", 0, true);
            app.closeCapture();
        });
        address.setOnEditorActionListener((v, id, event) -> {
            String u = v.getText().toString();
            if (valid(u)) {
                web.loadUrl(u);
                web.requestFocus();
            }
            return true;
        });
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setDomStorageEnabled(true);
        settings.setBuiltInZoomControls(true);
        settings.setDisplayZoomControls(false);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(true);
        web.setWebChromeClient(new WebChromeClient());
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                return !valid(r.getUrl().toString());
            }
            @Override
            public void onPageStarted(WebView v, String u, Bitmap icon) {
                address.setText(u);
            }
            @Override
            public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest req) {
                Uri u = req.getUrl();
                String path = u.getPath();
                String accept = req.getRequestHeaders().get("Accept");
                String dest = req.getRequestHeaders().get("Sec-Fetch-Dest");
                if (path != null && "GET".equals(req.getMethod()) && valid(u.toString())) {
                    String mime = "video".equals(dest) ? "video/*" : "audio".equals(dest) ? "audio/*" : "";
                    if (FILE.matcher(path).find() || !mime.isEmpty()
                        || req.getRequestHeaders().containsKey("Range")
                        || (accept != null && accept.matches("^(video|audio)/.*"))
                        || path.matches("(?i).*/(download|videoplayback|play)(/.*)?$")) {
                        main.post(() -> found(u.toString(), mime, 0, false));
                    }
                }
                return null;
            }
        });
        web.setDownloadListener((uri, ua, disposition, mime, length) -> found(uri, mime, length, false));
        web.loadUrl(url);
        main.postDelayed(scan, 1300);
    }
    // No native bridge is exposed to the visited page. Only read resource URLs.
    private final Runnable scan = new Runnable() {
        @Override
        public void run() {
            if (disposed)
                return;
            web.evaluateJavascript(inspector, s -> {
                try {
                    JSONArray urls = new JSONArray(s);
                    for (int i = 0; i < urls.length(); i++) {
                        JSONObject row = urls.getJSONObject(i);
                        found(row.optString("url"), row.optString("mime"), 0, false);
                    }
                } catch (Exception ignored) {
                }
            });
            main.postDelayed(this, 1800);
        }
    };
    private Button button(String text) {
        Button b = new Button(app);
        b.setText(text);
        b.setTextSize(13);
        b.setTextColor(0xff345df5);
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setBackgroundColor(Color.WHITE);
        b.setPadding(24, 8, 24, 8);
        return b;
    }
    private void found(String url, String mime, long size, boolean page) {
        if (disposed || !valid(url) || seen.size() >= 500 || !seen.add(url))
            return;
        try {
            String referer = "";
            if (valid(web.getUrl())) {
                Uri u = Uri.parse(web.getUrl());
                referer = u.getScheme() + "://" + u.getEncodedAuthority() + "/";
            }
            app.event(new JSONObject()
                          .put("event", "capture")
                          .put("url", url)
                          .put("mime", mime == null ? "" : mime)
                          .put("size", size)
                          .put("referer", referer)
                          .put("page", page));
            results.setText("查看资源 (" + seen.size() + ")");
        } catch (JSONException ignored) {
        }
    }
    boolean back() {
        if (!web.canGoBack())
            return false;
        web.goBack();
        return true;
    }
    void dispose() {
        disposed = true;
        main.removeCallbacksAndMessages(null);
        web.stopLoading();
        removeView(web);
        web.destroy();
    }
}
