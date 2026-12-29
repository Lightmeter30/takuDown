package org.takudown.app;

import android.app.*;
import android.content.Intent;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import org.json.JSONObject;

public final class DownloadService extends Service {
    private final Handler handler = new Handler(Looper.getMainLooper());
    private static final String CHANNEL = "transfers";
    private Notification notification(String text) {
        PendingIntent open = PendingIntent.getActivity(this, 0,
            new Intent(this, MainActivity.class)
                .setFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle("takuDown")
            .setContentText(text)
            .setOnlyAlertOnce(true)
            .setOngoing(true)
            .setContentIntent(open)
            .build();
    }
    private final Runnable tick = new Runnable() {
        @Override
        public void run() {
            try {
                JSONObject state =
                    new JSONObject(MainActivity.request("{\"action\":\"list\"}")).getJSONObject("result");
                int n = state.getInt("active");
                if (n == 0) {
                    stopSelf();
                    return;
                }
                getSystemService(NotificationManager.class)
                    .notify(14, notification("正在下载 " + n + " 个任务"));
                handler.postDelayed(this, 2000);
            } catch (Exception ex) {
                stopSelf();
            }
        }
    };
    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        getSystemService(NotificationManager.class)
            .createNotificationChannel(
                new NotificationChannel(CHANNEL, "下载进度", NotificationManager.IMPORTANCE_LOW));
        startForeground(14, notification("正在准备下载"));
        handler.removeCallbacks(tick);
        handler.postDelayed(tick, 1500);
        return START_NOT_STICKY;
    }
    @Override
    public void onTimeout(int startId, int fgsType) {
        MainActivity.request("{\"action\":\"pauseAll\"}");
        stopSelf();
    }
    @Override
    public void onDestroy() {
        handler.removeCallbacks(tick);
        super.onDestroy();
    }
    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
