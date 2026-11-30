package io.github.damorisu.gazette;

import android.app.Application;
import android.os.Handler;
import android.os.Looper;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public final class Gazette extends Application {
    public interface Callback { void done(JSONObject value); }
    private final ExecutorService core = Executors.newSingleThreadExecutor();
    private final ExecutorService network = Executors.newFixedThreadPool(4);
    private final Handler main = new Handler(Looper.getMainLooper());
    private long handle;
    private boolean refreshing;
    private boolean terminating;
    private final java.util.HashSet<String> attempted = new java.util.HashSet<>();
    private final java.util.ArrayList<Runnable> refreshWaiters = new java.util.ArrayList<>();
    private volatile String lastError = "";
    private volatile long lastRefresh;

    @Override public void onCreate() {
        super.onCreate();
        core.execute(() -> {
            try {
                handle = Core.open(getFilesDir().getAbsolutePath().getBytes(StandardCharsets.UTF_8));
                if (handle == 0) lastError = "저장소를 열 수 없습니다";
            } catch (Throwable e) { lastError = e.toString(); }
        });
        RefreshJob.schedule(this);
    }

    public String error() { return lastError; }
    public long lastRefresh() { return lastRefresh; }
    public static JSONObject object() { return new JSONObject(); }
    public static JSONObject put(JSONObject value, String key, Object entry) {
        try { value.put(key, entry); } catch (org.json.JSONException e) { throw new IllegalArgumentException(e); }
        return value;
    }
    private JSONObject invoke(int op, JSONObject arg, byte[] body, boolean flag) {
        try {
            if (handle == 0) throw new IllegalStateException("저장소를 열 수 없습니다");
            JSONObject result = new JSONObject(new String(Core.call(handle, op,
                arg.toString().getBytes(StandardCharsets.UTF_8), body, System.currentTimeMillis() / 1000, flag), StandardCharsets.UTF_8));
            if (result.has("error") && !result.isNull("error")) lastError = result.optString("error");
            return result;
        } catch (Throwable e) {
            lastError = e.toString();
            return put(object(), "error", lastError);
        }
    }
    private void request(int op, JSONObject arg, Callback callback) {
        core.execute(() -> {
            JSONObject result = invoke(op, arg, new byte[0], false);
            if (callback != null) main.post(() -> callback.done(result));
        });
    }
    public void feed(JSONObject query, Callback callback) { request(Core.FEED, query, callback); }
    public void config(Callback callback) { request(Core.CONFIG, object(), callback); }
    public void setConfig(JSONObject config, Callback callback) { request(Core.SET_CONFIG, config, callback); }
    public void event(String id, String action, Callback callback) {
        request(Core.EVENT, put(put(object(), "item_id", id), "action", action), callback);
    }
    public void refresh(boolean force, Runnable completion) {
        core.execute(() -> {
            if (completion != null) refreshWaiters.add(completion);
            if (refreshing) return;
            refreshing = true;
            attempted.clear();
            lastError = "";
            nextPlan(force);
        });
    }
    private void finishRefresh() {
        refreshing = false;
        lastRefresh = System.currentTimeMillis();
        for (Runnable waiter : refreshWaiters) main.post(waiter);
        refreshWaiters.clear();
        if (terminating) close();
    }
    private void nextPlan(boolean force) {
        JSONObject plan = invoke(Core.FETCH_PLAN, object(), new byte[0], force);
        JSONArray planned = plan.optJSONArray("requests");
        JSONArray requests = new JSONArray();
        if (planned != null) for (int i = 0; i < planned.length(); i++) {
            JSONObject request = planned.optJSONObject(i);
            if (request != null && attempted.add(request.optString("id") + "\n" + request.optString("url"))) requests.put(request);
        }
        if (requests.length() == 0) { finishRefresh(); return; }
        int[] remaining = { requests.length() };
        for (int i = 0; i < requests.length(); i++) {
            JSONObject request = requests.optJSONObject(i);
            network.execute(() -> {
                JSONObject response = put(object(), "request_id", request.optString("id"));
                byte[] body = new byte[0];
                HttpURLConnection connection = null;
                try {
                    connection = (HttpURLConnection) new URL(request.getString("url")).openConnection();
                    connection.setUseCaches(false);
                    connection.setConnectTimeout(request.optInt("timeout_ms", 30000));
                    connection.setReadTimeout(request.optInt("timeout_ms", 30000));
                    JSONObject headers = request.optJSONObject("headers");
                    if (headers != null) {
                        java.util.Iterator<String> keys = headers.keys();
                        while (keys.hasNext()) { String key = keys.next(); connection.setRequestProperty(key, headers.getString(key)); }
                    }
                    int status = connection.getResponseCode();
                    put(response, "status", status);
                    put(response, "final_url", connection.getURL().toString());
                    JSONObject received = object();
                    for (Map.Entry<String, List<String>> header : connection.getHeaderFields().entrySet()) {
                        if (header.getKey() != null) put(received, header.getKey(), String.join(", ", header.getValue()));
                    }
                    put(response, "headers", received);
                    InputStream stream = status >= 400 ? connection.getErrorStream() : status == 304 ? null : connection.getInputStream();
                    if (stream != null) {
                        try (InputStream input = stream; java.io.ByteArrayOutputStream output = new java.io.ByteArrayOutputStream()) {
                            byte[] buffer = new byte[8192];
                            int size;
                            while ((size = input.read(buffer)) != -1) output.write(buffer, 0, size);
                            body = output.toByteArray();
                        }
                    }
                } catch (Exception e) {
                    put(response, "status", 0);
                    put(response, "final_url", request.optString("url"));
                    put(response, "headers", object());
                } finally { if (connection != null) connection.disconnect(); }
                byte[] receivedBody = body;
                core.execute(() -> {
                    JSONObject result = invoke(Core.INGEST, response, receivedBody, false);
                    if (!result.isNull("error") && !result.optString("error").isEmpty()) lastError = result.optString("error");
                    if (--remaining[0] == 0) nextPlan(false);
                });
            });
        }
    }
    private void close() {
        if (handle != 0) { Core.close(handle); handle = 0; }
        network.shutdown();
        core.shutdown();
    }
    @Override public void onTerminate() {
        core.execute(() -> { terminating = true; if (!refreshing) close(); });
        super.onTerminate();
    }
}
