package io.github.damorisu.gazette;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.view.View;
import android.widget.*;
import org.json.JSONArray;
import org.json.JSONObject;

public final class MainActivity extends Activity {
    private Gazette engine;
    private SearchView search;
    private TextView error;
    private Button tagHeader;
    private LinearLayout trends;
    private CardAdapter adapter;
    private String tab = "today";
    private String tag = "";
    private String query = "";
    private boolean openFirst;
    private int generation;
    private final String[] tabs = {"today", "papers", "models", "news", "saved"};

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        engine = (Gazette) getApplication();
        if (state != null) {
            tab = state.getString("tab", "today");
            tag = state.getString("tag", "");
            query = state.getString("query", "");
            openFirst = state.getBoolean("openFirst");
        } else openFirst = getIntent().getBooleanExtra("open_first", false);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setFitsSystemWindows(true);
        LinearLayout toolbar = new LinearLayout(this);
        search = new SearchView(this);
        search.setIconifiedByDefault(false);
        search.setQueryHint("검색");
        toolbar.addView(search, new LinearLayout.LayoutParams(0, -2, 1));
        Button refresh = new Button(this);
        refresh.setText("새로고침");
        refresh.setOnClickListener(v -> refresh(false));
        toolbar.addView(refresh);
        Button settings = new Button(this);
        settings.setText("설정");
        settings.setOnClickListener(v -> startActivity(new Intent(this, SettingsActivity.class)));
        toolbar.addView(settings);
        root.addView(toolbar);
        error = new TextView(this);
        error.setPadding(16, 4, 16, 4);
        root.addView(error);
        tagHeader = new Button(this);
        tagHeader.setOnClickListener(v -> { tag = ""; load(); });
        root.addView(tagHeader);
        HorizontalScrollView scrolling = new HorizontalScrollView(this);
        trends = new LinearLayout(this);
        scrolling.addView(trends);
        root.addView(scrolling);
        ListView list = new ListView(this);
        adapter = new CardAdapter(this, engine, this::load, this::filterTag);
        list.setAdapter(adapter);
        list.setOnItemClickListener((parent, view, position, id) -> open(adapter.card(position)));
        list.setOnItemLongClickListener((parent, view, position, id) -> { adapter.menu(view, adapter.card(position)); return true; });
        TextView empty = new TextView(this);
        empty.setText("표시할 소식이 없습니다");
        empty.setGravity(android.view.Gravity.CENTER);
        root.addView(empty);
        list.setEmptyView(empty);
        root.addView(list, new LinearLayout.LayoutParams(-1, 0, 1));
        LinearLayout navigation = new LinearLayout(this);
        String[] labels = {"오늘", "논문", "모델", "뉴스", "저장함"};
        for (int i = 0; i < tabs.length; i++) {
            String selected = tabs[i];
            Button button = new Button(this);
            button.setText(labels[i]);
            button.setTextSize(12);
            button.setPadding(0, 0, 0, 0);
            button.setOnClickListener(v -> { tab = selected; load(); });
            navigation.addView(button, new LinearLayout.LayoutParams(0, -2, 1));
        }
        root.addView(navigation);
        setContentView(root);
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::back);
        }
        search.setQuery(query, false);
        search.setOnQueryTextListener(new SearchView.OnQueryTextListener() {
            public boolean onQueryTextSubmit(String text) { search.clearFocus(); return true; }
            public boolean onQueryTextChange(String text) { query = text; load(); return true; }
        });
    }
    @Override protected void onResume() {
        super.onResume();
        load();
        if (System.currentTimeMillis() - engine.lastRefresh() > 30 * 60 * 1000L) refresh(false);
    }
    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        openFirst = intent.getBooleanExtra("open_first", false);
        load();
    }
    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putString("tab", tab);
        state.putString("tag", tag);
        state.putString("query", query);
        state.putBoolean("openFirst", openFirst);
    }
    void refresh(boolean force) {
        error.setText("소식을 받고 있습니다…");
        engine.refresh(force, this::load);
    }
    void filterTag(String value) { tag = value; load(); }
    void load() {
        int current = ++generation;
        JSONObject request = Gazette.put(Gazette.object(), "tab", tab);
        if (!query.isEmpty()) Gazette.put(request, "search", query);
        if (!tag.isEmpty()) Gazette.put(request, "tag", tag);
        engine.feed(request, result -> {
            if (isDestroyed() || current != generation) return;
            error.setText(engine.error());
            error.setVisibility(engine.error().isEmpty() ? View.GONE : View.VISIBLE);
            tagHeader.setText("#" + tag + " ✕");
            tagHeader.setVisibility(tag.isEmpty() ? View.GONE : View.VISIBLE);
            JSONArray items = result.optJSONArray("items");
            adapter.replace(items == null ? new JSONArray() : items);
            trends.removeAllViews();
            JSONArray trending = result.optJSONArray("trending");
            if (tab.equals("today") && trending != null) {
                for (int i = 0; i < trending.length(); i++) {
                    JSONObject item = trending.optJSONObject(i);
                    String term = item.optString("term");
                    Button chip = new Button(this);
                    chip.setText(term + " · " + item.optInt("count"));
                    chip.setOnClickListener(v -> search.setQuery(term, true));
                    trends.addView(chip);
                }
            }
            if (openFirst && adapter.getCount() > 0) {
                openFirst = false;
                getIntent().removeExtra("open_first");
                open(adapter.card(0));
            }
        });
    }
    void open(JSONObject card) {
        if (CardAdapter.browse(this, card.optString("url"))) engine.event(card.optString("id"), "open", null);
    }
    @Override public void onBackPressed() { back(); }
    private void back() {
        if (!tag.isEmpty()) { tag = ""; load(); }
        else if (!query.isEmpty()) search.setQuery("", false);
        else finish();
    }
}
