package io.github.damorisu.gazette;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;

public final class RefreshJob extends JobService {
    private JobParameters running;
    static void schedule(Context context) {
        JobScheduler scheduler = (JobScheduler) context.getSystemService(Context.JOB_SCHEDULER_SERVICE);
        JobInfo previous = scheduler.getPendingJob(1);
        if (previous == null) scheduler.schedule(new JobInfo.Builder(1, new ComponentName(context, RefreshJob.class))
            .setPeriodic(3 * 60 * 60 * 1000L).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setPersisted(true).build());
    }
    @Override public boolean onStartJob(JobParameters parameters) {
        running = parameters;
        ((Gazette) getApplication()).refresh(false, () -> {
            if (running == parameters) { running = null; jobFinished(parameters, false); }
        });
        return true;
    }
    @Override public boolean onStopJob(JobParameters parameters) { running = null; return true; }
}
