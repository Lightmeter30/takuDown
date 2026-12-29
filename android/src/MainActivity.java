package org.takudown.app;

import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.net.Uri;
import android.os.*;
import android.view.*;
import android.webkit.*;
import android.widget.*;
import org.json.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;

public final class MainActivity extends Activity {
    static {
        System.loadLibrary("takudown");
    }
    static native String request(String raw);
    private static final ExecutorService IO = Executors.newSingleThreadExecutor();
    private final Handler handler = new Handler(Looper.getMainLooper());
    private FrameLayout root;
    private WebView ui;
    private String shared;
    private boolean ready;
    private Capture capture;
    private String userAgent;
    private File output;
    private SharedPreferences prefs;

    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        root = new FrameLayout(this);
        root.setBackgroundColor(Color.WHITE);
        setContentView(root);
        getWindow().getDecorView().setSystemUiVisibility(
            View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        getWindow().setStatusBarColor(Color.WHITE);
        getWindow().setNavigationBarColor(Color.WHITE);
        if (Build.VERSION.SDK_INT >= 35)
            root.setOnApplyWindowInsetsListener((v, ins) -> {
                android.graphics.Insets i = ins.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                v.setPadding(i.left, i.top, i.right, i.bottom);
                return WindowInsets.CONSUMED;
            });
        TextView loading = new TextView(this);
        loading.setGravity(Gravity.CENTER);
        loading.setTextColor(0xff345df5);
        loading.setTextSize(16);
        loading.setText("takuDown\n正在准备下载组件…");
        root.addView(loading);
        prefs = getSharedPreferences("options", MODE_PRIVATE);
        receive(getIntent());
        File stateDir = new File(getNoBackupFilesDir(), "state");
        File tools = new File(getNoBackupFilesDir(), "tools");
        output = new File(getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), "takuDown");
        IO.execute(() -> {
            try {
                if (!started) {
                    File[] old =
                        stateDir.listFiles((f, name) -> name.startsWith("session-") && name.endsWith(".txt"));
                    if (old != null)
                        for (File f : old) f.delete();
                    try {
                        Storage.prepare(this, tools);
                    } catch (IOException ignored) {
                    }
                    call(new JSONObject()
                             .put("action", "init")
                             .put("state", stateDir.toString())
                             .put("output", output.toString())
                             .put("tools", tools.toString())
                             .put("native", getApplicationInfo().nativeLibraryDir));
                    started = true;
                }
                String html = Storage.asset(this, "index.html");
                handler.post(() -> {
                    if (!isDestroyed())
                        setup(html);
                });
            } catch (Exception e) {
                handler.post(() -> loading.setText("启动失败\n" + e.getMessage()));
            }
        });
    }
    static volatile boolean started;
    @SuppressWarnings("SetJavaScriptEnabled")
    private void setup(String html) {
        root.removeAllViews();
        ui = new WebView(this);
        root.addView(ui);
        ui.getSettings().setJavaScriptEnabled(true);
        ui.getSettings().setAllowFileAccess(false);
        ui.getSettings().setAllowContentAccess(false);
        ui.getSettings().setBlockNetworkLoads(true);
        ui.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                return true;
            }
        });
        userAgent = ui.getSettings().getUserAgentString();
        ui.addJavascriptInterface(new Bridge(), "Taku");
        ui.loadDataWithBaseURL("https://app.takudown.invalid/", html, "text/html", "utf-8", null);
    }
    private void receive(Intent intent) {
        if (Intent.ACTION_SEND.equals(intent.getAction()))
            shared = intent.getStringExtra(Intent.EXTRA_TEXT);
        if (Intent.ACTION_VIEW.equals(intent.getAction()))
            shared = intent.getDataString();
        if (ready && shared != null) {
            if (capture != null)
                closeCapture();
            notice("share", shared);
            shared = null;
        }
    }
    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        receive(intent);
    }
    void event(JSONObject data) {
        final String encoded =
            JSONObject.quote(data.toString()).replace("\u2028", "\\u2028").replace("\u2029", "\\u2029");
        handler.post(() -> {
            if (ui != null && !isDestroyed())
                ui.evaluateJavascript("deliver(JSON.parse(" + encoded + "))", null);
        });
    }
    void notice(String type, String text) {
        try {
            event(new JSONObject().put("event", type).put("text", text));
        } catch (JSONException ignored) {
        }
    }
    void closeCapture() {
        if (capture != null) {
            root.removeView(capture);
            capture.dispose();
            capture = null;
            ui.setVisibility(View.VISIBLE);
            notice("results", "");
        }
    }
    void notifyDownload() {
        startForegroundService(new Intent(this, DownloadService.class));
        if (Build.VERSION.SDK_INT >= 33
            && checkSelfPermission("android.permission.POST_NOTIFICATIONS")
                != PackageManager.PERMISSION_GRANTED
            && !prefs.getBoolean("asked", false)) {
            prefs.edit().putBoolean("asked", true).apply();
            requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 42);
        }
    }
    static Object call(JSONObject data) throws Exception {
        JSONObject result = new JSONObject(request(data.toString()));
        if (!result.optBoolean("ok"))
            throw new IOException(result.optString("error", "请求失败"));
        return result.get("result");
    }
    final class Bridge {
        @JavascriptInterface
        public void post(String raw) {
            handler.post(() -> {
                JSONObject reply = new JSONObject();
                try {
                    JSONObject m = new JSONObject(raw);
                    reply.put("seq", m.getLong("seq"));
                    if ("catalog".equals(m.optString("action"))) {
                        if ("quark".equals(m.optString("type"))) {
                            m.put("cookie",
                                CookieManager.getInstance().getCookie(
                                    "https://drive-pc.quark.cn/1/clouddrive/file/sort"));
                            m.put("agent", userAgent);
                        }
                        IO.execute(() -> {
                            try {
                                reply.put("result", call(m)).put("ok", true);
                            } catch (Exception ex) {
                                try {
                                    reply.put("ok", false).put("error", ex.getMessage());
                                } catch (JSONException ignored) {
                                }
                            }
                            event(reply);
                        });
                        return;
                    }
                    reply.put("result", dispatch(m)).put("ok", true);
                } catch (Exception e) {
                    try {
                        reply.put("ok", false).put("error", e.getMessage());
                    } catch (JSONException ignored) {
                    }
                }
                event(reply);
            });
        }
    }
    private Object dispatch(JSONObject m) throws Exception {
        String action = m.getString("action");
        ClipboardManager clip = getSystemService(ClipboardManager.class);
        switch (action) {
            case "preferences":
                return new JSONObject(prefs.getAll());
            case "preference":
                prefs.edit().putString(m.getString("key"), m.getString("value")).apply();
                return true;
            case "ready":
                ready = true;
                if (shared != null) {
                    notice("share", shared);
                    shared = null;
                }
                return true;
            case "paste":
                ClipData data = clip.getPrimaryClip();
                if (data == null || data.getItemCount() == 0)
                    throw new IOException("剪贴板没有内容");
                return data.getItemAt(0).coerceToText(this).toString();
            case "copy":
                clip.setPrimaryClip(ClipData.newPlainText("链接", m.getString("text")));
                return true;
            case "torrent":
                Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                                  .addCategory(Intent.CATEGORY_OPENABLE)
                                  .setType("*/*");
                startActivityForResult(pick, 6);
                return true;
            case "reveal":
                File source = new File(call(m).toString());
                if (!source.getCanonicalPath().startsWith(output.getCanonicalPath() + "/"))
                    throw new IOException("文件不可用");
                notice("notice", "正在导出文件…");
                IO.execute(() -> {
                    try {
                        Storage.export(this, source, Environment.DIRECTORY_DOWNLOADS + "/takuDown");
                        notice("notice", "已导出到 Download/takuDown");
                    } catch (Exception ex) {
                        notice("notice", "导出失败。" + ex.getMessage());
                    }
                });
                return true;
            case "browse":
                String url = m.getString("url");
                if (!Capture.valid(url))
                    throw new IOException("网页地址不正确");
                closeCapture();
                capture = new Capture(this, url);
                ui.setVisibility(View.GONE);
                root.addView(capture);
                return true;
            case "wipe":
                closeCapture();
                request("{\"action\":\"disconnect\",\"forgetSessions\":true}");
                CookieManager.getInstance().removeAllCookies(null);
                WebStorage.getInstance().deleteAllData();
                ui.clearCache(true);
                return true;
            case "add":
                if (m.has("session")) {
                    m.put("agent", userAgent);
                    if (m.optBoolean("session") && Capture.valid(m.getString("url")))
                        m.put("cookie", CookieManager.getInstance().getCookie(m.getString("url")));
                }
                break;
        }
        Object result = call(m);
        if (action.equals("add") || action.startsWith("resume"))
            notifyDownload();
        return result;
    }
    @Override
    protected void onActivityResult(int code, int status, Intent intent) {
        super.onActivityResult(code, status, intent);
        if (code != 6 || status != RESULT_OK || intent == null || intent.getData() == null)
            return;
        Uri uri = intent.getData();
        IO.execute(() -> {
            File local = null;
            try {
                local = File.createTempFile("seed", ".torrent", getCacheDir());
                try (InputStream in = getContentResolver().openInputStream(uri);
                     OutputStream out = new FileOutputStream(local)) {
                    if (in == null)
                        throw new IOException("无法打开文件");
                    Storage.copy(in, out, 16 * 1024 * 1024);
                }
                call(new JSONObject()
                         .put("action", "localTorrent")
                         .put("path", local.toString())
                         .put("name", "BT 下载"));
                handler.post(this::notifyDownload);
                notice("notice", "已添加 BT 任务");
            } catch (Exception ex) {
                notice("notice", ex.getMessage());
            } finally {
                if (local != null)
                    local.delete();
            }
        });
    }
    @Override
    public void onBackPressed() {
        if (capture != null) {
            if (!capture.back())
                closeCapture();
            return;
        }
        if (ui != null)
            ui.evaluateJavascript("if(!document.getElementById('modal').hidden){document.getElementById('no')"
                                  + ".click();true}else if(current!=='all'){view('all');true}else{false}",
                result -> {
                    if (!"true".equals(result))
                        moveTaskToBack(true);
                });
        else
            super.onBackPressed();
    }
    @Override
    protected void onDestroy() {
        if (capture != null)
            capture.dispose();
        if (ui != null) {
            ui.removeJavascriptInterface("Taku");
            ui.destroy();
            ui = null;
        }
        super.onDestroy();
    }
}
