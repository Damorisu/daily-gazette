package io.github.damorisu.gazette;

import android.app.job.*;
import android.content.*;

public final class RefreshJob extends JobService {
    private volatile JobParameters running;
    public static void schedule(Context context) {
        JobScheduler scheduler = context.getSystemService(JobScheduler.class);
        JobInfo pending = scheduler.getPendingJob(1);
        if (pending == null || pending.getIntervalMillis() != 60 * 60 * 1000L) scheduler.schedule(new JobInfo.Builder(1, new ComponentName(context, RefreshJob.class))
            .setPeriodic(60 * 60 * 1000L).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setPersisted(true).build());
    }
    @Override public boolean onStartJob(JobParameters parameters) {
        running = parameters;
        new Thread(() -> {
            boolean retry = false;
            try {
                org.json.JSONObject result = new org.json.JSONObject(new String(Native.refresh(Native.directory(this), false), java.nio.charset.StandardCharsets.UTF_8));
                retry = result.has("error") || result.optJSONArray("failures") != null && result.optJSONArray("failures").length() > 0;
                GazetteWidget.updateAll(this);
            } catch (Exception | LinkageError error) { retry = true; }
            boolean reschedule = retry;
            new android.os.Handler(getMainLooper()).post(() -> {
                if (running == parameters) { running = null; jobFinished(parameters, reschedule); }
            });
        }, "gazette-refresh").start();
        return true;
    }
    @Override public boolean onStopJob(JobParameters parameters) { running = null; return true; }
}
