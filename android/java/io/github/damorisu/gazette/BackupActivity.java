package io.github.damorisu.gazette;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.widget.Toast;
import java.io.*;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;

public final class BackupActivity extends Activity {
    private boolean exporting;
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        String mode = getIntent().getStringExtra("mode");
        if (!"export".equals(mode) && !"import".equals(mode)) { done("백업 모드가 올바르지 않습니다"); return; }
        exporting = "export".equals(mode);
        if (state != null) return;
        Intent picker = new Intent(exporting ? Intent.ACTION_CREATE_DOCUMENT : Intent.ACTION_OPEN_DOCUMENT)
            .setType("application/json").addCategory(Intent.CATEGORY_OPENABLE);
        if (exporting) picker.putExtra(Intent.EXTRA_TITLE, "daily-gazette-backup-" + new java.text.SimpleDateFormat("yyyy-MM-dd", java.util.Locale.ROOT).format(new java.util.Date()) + ".json");
        try { startActivityForResult(picker, 1); }
        catch (android.content.ActivityNotFoundException error) { done("파일 선택기를 찾을 수 없습니다"); }
    }
    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != 1) return;
        if (result != RESULT_OK || data == null || data.getData() == null) { done("백업을 취소했습니다"); return; }
        Uri uri = data.getData();
        new Thread(() -> {
            String message;
            try {
                byte[] directory = Native.directory(this);
                if (exporting) {
                    byte[] bytes = Native.exportBackup(directory);
                    JSONObject response = new JSONObject(new String(bytes, StandardCharsets.UTF_8));
                    if (response.has("error")) throw new IOException(response.getString("error"));
                    try (OutputStream output = getContentResolver().openOutputStream(uri, "wt")) {
                        if (output == null) throw new IOException("파일을 열 수 없습니다");
                        output.write(bytes);
                    }
                } else {
                    ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                    try (InputStream input = getContentResolver().openInputStream(uri)) {
                        if (input == null) throw new IOException("파일을 열 수 없습니다");
                        byte[] buffer = new byte[8192];
                        int count;
                        while ((count = input.read(buffer)) != -1) bytes.write(buffer, 0, count);
                    }
                    JSONObject response = new JSONObject(new String(Native.importBackup(directory, bytes.toByteArray()), StandardCharsets.UTF_8));
                    if (!response.optBoolean("ok")) throw new IOException(response.optString("error", "가져오기 실패"));
                    GazetteWidget.updateAll(this);
                }
                message = exporting ? "백업을 내보냈습니다" : "백업을 가져왔습니다";
            } catch (Exception | LinkageError error) { message = "백업 실패: " + error.getMessage(); }
            String outcome = message;
            runOnUiThread(() -> done(outcome));
        }, "gazette-backup").start();
    }
    private void done(String message) { Toast.makeText(this, message, Toast.LENGTH_LONG).show(); finish(); }
}
