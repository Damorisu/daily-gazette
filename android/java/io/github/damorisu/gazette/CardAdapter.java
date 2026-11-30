package io.github.damorisu.gazette;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.Uri;
import android.text.format.DateUtils;
import android.view.View;
import android.view.ViewGroup;
import android.widget.*;
import org.json.JSONArray;
import org.json.JSONObject;

final class CardAdapter extends BaseAdapter {
    interface TagClick { void select(String tag); }
    private final Activity activity;
    private final Gazette engine;
    private final Runnable changed;
    private final TagClick tagClick;
    private JSONArray cards = new JSONArray();
    private final java.util.HashSet<String> impressions = new java.util.HashSet<>();
    CardAdapter(Activity activity, Gazette engine, Runnable changed, TagClick tagClick) {
        this.activity = activity; this.engine = engine; this.changed = changed; this.tagClick = tagClick;
    }
    void replace(JSONArray value) { cards = value; notifyDataSetChanged(); }
    JSONObject card(int position) { return cards.optJSONObject(position); }
    @Override public int getCount() { return cards.length(); }
    @Override public Object getItem(int position) { return card(position); }
    @Override public long getItemId(int position) { return position; }
    private void text(LinearLayout row, String value, int size, boolean bold) {
        if (value.isEmpty()) return;
        TextView label = new TextView(activity);
        label.setText(value);
        label.setTextSize(size);
        label.setPadding(0, 4, 0, 4);
        if (bold) label.setTypeface(null, android.graphics.Typeface.BOLD);
        row.addView(label);
    }
    private String joined(JSONArray values) {
        if (values == null) return "";
        java.util.ArrayList<String> parts = new java.util.ArrayList<>();
        for (int i = 0; i < values.length(); i++) parts.add(values.optString(i));
        return String.join(" · ", parts);
    }
    @Override public View getView(int position, View recycled, ViewGroup parent) {
        JSONObject item = card(position);
        LinearLayout row = new LinearLayout(activity);
        row.setOrientation(LinearLayout.VERTICAL);
        int padding = (int) (16 * activity.getResources().getDisplayMetrics().density);
        row.setPadding(padding, padding / 2, padding, padding / 2);
        String kind = item.optString("kind");
        String badge = kind.equals("paper") ? "논문" : kind.equals("model") ? "모델" : kind.equals("space") ? "스페이스" : kind.equals("post") ? "글" : "뉴스";
        long published = item.optLong("published") * 1000;
        String time = published > 0 ? DateUtils.getRelativeTimeSpanString(published, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS).toString() : "";
        text(row, "[" + badge + "] " + joined(item.optJSONArray("sources")) + " · " + time, 12, false);
        text(row, (item.optBoolean("saved") ? "★ " : "") + item.optString("title"), 19, true);
        text(row, item.isNull("key_sentence") ? "" : item.optString("key_sentence"), 14, false);
        JSONArray signals = item.optJSONArray("signals");
        java.util.ArrayList<String> signalText = new java.util.ArrayList<>();
        if (signals != null) for (int i = 0; i < signals.length(); i++) {
            JSONObject signal = signals.optJSONObject(i);
            signalText.add(signal.optString("label") + " " + signal.optString("value"));
        }
        text(row, String.join(" · ", signalText), 12, false);
        int story = item.optInt("story_size", 1);
        text(row, (story > 1 ? "같은 소식 " + story + "곳  " : "") + (item.optBoolean("exploration") ? "탐색" : ""), 12, false);
        HorizontalScrollView scroll = new HorizontalScrollView(activity);
        scroll.setFocusable(false);
        LinearLayout tags = new LinearLayout(activity);
        JSONArray values = item.optJSONArray("tags");
        if (values != null) for (int i = 0; i < values.length(); i++) {
            String tag = values.optString(i);
            Button chip = new Button(activity);
            chip.setText("#" + tag);
            chip.setTextSize(12);
            chip.setFocusable(false);
            chip.setOnClickListener(v -> tagClick.select(tag));
            tags.addView(chip);
        }
        scroll.addView(tags);
        row.addView(scroll);
        String impression = item.optString("id") + ":" + System.currentTimeMillis() / DateUtils.DAY_IN_MILLIS;
        if (impressions.add(impression)) engine.event(item.optString("id"), "impression", null);
        return row;
    }
    void menu(View anchor, JSONObject item) {
        PopupMenu popup = new PopupMenu(activity, anchor);
        String[] labels = {item.optBoolean("saved") ? "저장 취소" : "저장", "이런 것 더", "이런 것 덜", "숨기기"};
        String[] actions = {item.optBoolean("saved") ? "unsave" : "save", "more", "less", "hide"};
        for (int i = 0; i < labels.length; i++) popup.getMenu().add(0, i, i, labels[i]);
        JSONArray links = item.optJSONArray("links");
        if (links != null) for (int i = 0; i < links.length(); i++) popup.getMenu().add(0, 100 + i, 100 + i, links.optJSONObject(i).optString("label"));
        popup.setOnMenuItemClickListener(selected -> {
            int id = selected.getItemId();
            if (id < actions.length) engine.event(item.optString("id"), actions[id], result -> changed.run());
            else if (links != null && browse(activity, links.optJSONObject(id - 100).optString("url"))) engine.event(item.optString("id"), "open", null);
            return true;
        });
        popup.show();
    }
    static boolean browse(Activity activity, String url) {
        Uri uri = Uri.parse(url);
        if (!"https".equalsIgnoreCase(uri.getScheme()) && !"http".equalsIgnoreCase(uri.getScheme())) {
            Toast.makeText(activity, "열 수 없는 주소입니다", Toast.LENGTH_SHORT).show();
            return false;
        }
        try { activity.startActivity(new Intent(Intent.ACTION_VIEW, uri)); return true; }
        catch (ActivityNotFoundException e) { Toast.makeText(activity, "브라우저를 찾을 수 없습니다", Toast.LENGTH_SHORT).show(); return false; }
    }
}
