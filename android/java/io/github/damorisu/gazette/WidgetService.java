package io.github.damorisu.gazette;

import android.content.*;
import android.widget.*;
import org.json.*;
import java.nio.charset.StandardCharsets;

public final class WidgetService extends RemoteViewsService {
    @Override public RemoteViewsFactory onGetViewFactory(Intent intent) { return new Factory(getApplicationContext()); }
    private static final class Factory implements RemoteViewsFactory {
        private final Context context;
        private JSONArray items = new JSONArray();
        Factory(Context context) { this.context = context; }
        public void onCreate() {}
        public void onDataSetChanged() {
            try {
                JSONObject result = new JSONObject(new String(Native.feed(Native.directory(context), "{\"tab\":\"today\",\"limit\":8}".getBytes(StandardCharsets.UTF_8)), StandardCharsets.UTF_8));
                JSONArray next = result.optJSONArray("items");
                items = next == null ? new JSONArray() : next;
            } catch (Exception | LinkageError error) { items = new JSONArray(); }
        }
        public void onDestroy() { items = new JSONArray(); }
        public int getCount() { return Math.min(8, items.length()); }
        public RemoteViews getViewAt(int position) {
            JSONObject item = items.optJSONObject(position);
            if (item == null) return null;
            RemoteViews view = new RemoteViews(context.getPackageName(), R.layout.widget_row);
            view.setTextViewText(R.id.title, item.optString("title"));
            JSONArray sources = item.optJSONArray("sources");
            StringBuilder names = new StringBuilder();
            if (sources != null) for (int i = 0; i < sources.length(); i++) {
                if (i > 0) names.append(" · ");
                names.append(sources.optString(i));
            }
            view.setTextViewText(R.id.source, names.toString());
            view.setOnClickFillInIntent(R.id.row, new Intent().putExtra("item_id", item.optString("id")).putExtra("url", item.optString("url")));
            return view;
        }
        public RemoteViews getLoadingView() { return null; }
        public int getViewTypeCount() { return 1; }
        public long getItemId(int position) { return position; }
        public boolean hasStableIds() { return false; }
    }
}
