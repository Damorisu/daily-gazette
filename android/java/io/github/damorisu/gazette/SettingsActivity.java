package io.github.damorisu.gazette;

import android.app.Activity;
import android.os.Bundle;
import android.widget.*;
import org.json.JSONArray;
import org.json.JSONObject;

public final class SettingsActivity extends Activity {
    private Gazette engine;
    private EditText keywords;
    private EditText categories;
    private EditText feeds;
    private TextView status;
    private final Switch[] switches = new Switch[4];
    private final String[] keys = {"hf_papers", "hf_models", "hf_spaces", "hacker_news"};
    private JSONObject config;
    private Button save;
    private Button refresh;
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        engine = (Gazette) getApplication();
        ScrollView scroll = new ScrollView(this);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setFitsSystemWindows(true);
        root.setPadding(20, 20, 20, 20);
        TextView heading = new TextView(this);
        heading.setText("설정"); heading.setTextSize(24); root.addView(heading);
        keywords = field(root, "관심 키워드 (쉼표로 구분)", false);
        categories = field(root, "arXiv 카테고리 (쉼표로 구분)", false);
        String[] labels = {"허깅페이스 논문", "허깅페이스 모델", "허깅페이스 스페이스", "Hacker News"};
        for (int i = 0; i < switches.length; i++) {
            switches[i] = new Switch(this); switches[i].setText(labels[i]); root.addView(switches[i]);
        }
        feeds = field(root, "피드: 한 줄에 이름 | 주소 | news 또는 post", true);
        status = new TextView(this); root.addView(status);
        save = new Button(this); save.setText("저장"); save.setEnabled(false); root.addView(save);
        save.setOnClickListener(v -> save());
        refresh = new Button(this); refresh.setText("지금 모두 새로 받기"); root.addView(refresh);
        refresh.setOnClickListener(v -> {
            refresh.setEnabled(false); status.setText("소식을 받고 있습니다…");
            engine.refresh(true, () -> { if (!isDestroyed()) { refresh.setEnabled(true); status.setText(engine.error().isEmpty() ? "받기를 마쳤습니다" : engine.error()); } });
        });
        scroll.addView(root); setContentView(scroll);
        engine.config(value -> {
            if (isDestroyed()) return;
            if (value.has("error")) { status.setText(value.optString("error")); return; }
            config = value;
            keywords.setText(comma(value.optJSONArray("keywords")));
            categories.setText(comma(value.optJSONArray("arxiv_categories")));
            for (int i = 0; i < keys.length; i++) switches[i].setChecked(value.optBoolean(keys[i]));
            JSONArray list = value.optJSONArray("feeds");
            StringBuilder lines = new StringBuilder();
            if (list != null) for (int i = 0; i < list.length(); i++) {
                JSONObject feed = list.optJSONObject(i);
                lines.append(feed.optString("name")).append(" | ").append(feed.optString("url")).append(" | ").append(feed.optString("kind")).append('\n');
            }
            feeds.setText(lines.toString()); save.setEnabled(true);
        });
    }
    private EditText field(LinearLayout root, String label, boolean multiline) {
        TextView title = new TextView(this); title.setText(label); root.addView(title);
        EditText field = new EditText(this);
        field.setSingleLine(!multiline);
        if (multiline) { field.setMinLines(4); field.setGravity(android.view.Gravity.TOP); }
        root.addView(field); return field;
    }
    private String comma(JSONArray values) {
        java.util.ArrayList<String> items = new java.util.ArrayList<>();
        if (values != null) for (int i = 0; i < values.length(); i++) items.add(values.optString(i));
        return String.join(", ", items);
    }
    private JSONArray split(EditText field) {
        JSONArray values = new JSONArray();
        for (String value : field.getText().toString().split(",")) if (!value.trim().isEmpty()) values.put(value.trim());
        return values;
    }
    private void save() {
        JSONArray list = new JSONArray();
        for (String line : feeds.getText().toString().split("\\R")) {
            if (line.trim().isEmpty()) continue;
            String[] parts = line.split("\\|", -1);
            if (parts.length != 3 || parts[0].trim().isEmpty() || !(parts[2].trim().equals("news") || parts[2].trim().equals("post"))) {
                status.setText("피드를 이름 | 주소 | news 또는 post 형식으로 입력하세요"); return;
            }
            android.net.Uri uri = android.net.Uri.parse(parts[1].trim());
            if (!("https".equalsIgnoreCase(uri.getScheme()) || "http".equalsIgnoreCase(uri.getScheme())) || uri.getHost() == null) {
                status.setText("피드 주소를 확인하세요"); return;
            }
            list.put(Gazette.put(Gazette.put(Gazette.put(Gazette.object(), "name", parts[0].trim()), "url", parts[1].trim()), "kind", parts[2].trim()));
        }
        Gazette.put(config, "keywords", split(keywords));
        Gazette.put(config, "arxiv_categories", split(categories));
        Gazette.put(config, "feeds", list);
        for (int i = 0; i < keys.length; i++) Gazette.put(config, keys[i], switches[i].isChecked());
        save.setEnabled(false);
        engine.setConfig(config, value -> {
            if (isDestroyed()) return;
            save.setEnabled(true);
            if (value.has("error")) status.setText(value.optString("error"));
            else { config = value; status.setText("저장했습니다"); }
        });
    }
}
