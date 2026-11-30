package io.github.damorisu.gazette;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;

public final class WidgetOpenActivity extends Activity {
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        String id = getIntent().getStringExtra("item_id");
        String url = getIntent().getStringExtra("url");
        if (url != null && (url.startsWith("https://") || url.startsWith("http://"))) {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
                new Thread(() -> {
                    try {
                        org.json.JSONObject event = new org.json.JSONObject().put("item_id", id).put("action", "open");
                        Native.event(Native.directory(getApplicationContext()), event.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
                    } catch (Exception | LinkageError error) { android.util.Log.e("Gazette", "열기 기록 실패", error); }
                }, "gazette-open").start();
            } catch (android.content.ActivityNotFoundException error) {
                android.widget.Toast.makeText(this, "브라우저를 찾을 수 없습니다", android.widget.Toast.LENGTH_LONG).show();
            }
        }
        finish();
    }
}
