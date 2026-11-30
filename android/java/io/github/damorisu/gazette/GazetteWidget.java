package io.github.damorisu.gazette;

import android.app.*;
import android.appwidget.*;
import android.content.*;
import android.widget.RemoteViews;

public final class GazetteWidget extends AppWidgetProvider {
    public static void updateAll(Context context) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        int[] ids = manager.getAppWidgetIds(new ComponentName(context, GazetteWidget.class));
        for (int id : ids) {
            RemoteViews views = new RemoteViews(context.getPackageName(), R.layout.widget);
            Intent service = new Intent(context, WidgetService.class).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id);
            service.setData(android.net.Uri.parse("gazette://widget/" + id));
            views.setRemoteAdapter(R.id.items, service);
            views.setEmptyView(R.id.items, R.id.empty);
            Intent launch = new Intent(context, NativeActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            views.setOnClickPendingIntent(R.id.heading, PendingIntent.getActivity(context, 0, launch, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE));
            Intent open = new Intent(context, WidgetOpenActivity.class);
            views.setPendingIntentTemplate(R.id.items, PendingIntent.getActivity(context, id, open, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE));
            manager.updateAppWidget(id, views);
        }
        manager.notifyAppWidgetViewDataChanged(ids, R.id.items);
    }
    @Override public void onUpdate(Context context, AppWidgetManager manager, int[] ids) { updateAll(context); }
}
