package io.papercut.cast

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

/**
 * Keeps casting alive while the phone sleeps. The TV fetches audio from the app's
 * LAN media server and the Rust session answers the TV's text requests; Android
 * would otherwise suspend both with the screen off.
 *
 * Flow: `start(context, title, stop, channel)` → foreground with a "Casting to
 * <TV>" notification (tap opens the app, Stop ends casting via `onStop`), a
 * partial wake lock and a high-performance Wi-Fi lock → `stop(context)`, Stop,
 * or the app being swiped away (`onTaskRemoved`, same `onStop` route, so the TV
 * stops even if Android keeps the process alive) → `onDestroy` releases both.
 */
class CastService : Service() {
    private var wake: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            end()
            return START_NOT_STICKY
        }
        val title = intent?.getStringExtra(EXTRA_TITLE).orEmpty()
        val stop = intent?.getStringExtra(EXTRA_STOP).orEmpty()
        val channel = intent?.getStringExtra(EXTRA_CHANNEL).orEmpty()
        val notification = notification(title, stop, channel)
        // A service started with startForegroundService must call this in time, even
        // when the intent is odd, or Android ends the app.
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
        if (title.isEmpty()) {
            stopSelf()
            return START_NOT_STICKY
        }
        acquire()
        return START_NOT_STICKY
    }

    /** Swiping the app from recents ends casting exactly like the notification's Stop. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        end()
        super.onTaskRemoved(rootIntent)
    }

    /** Tells Rust once (Stop and a swipe may both arrive), then stops the service. */
    private fun end() {
        onStop?.also { onStop = null }?.invoke()
        stopSelf()
    }

    override fun onDestroy() {
        wake?.takeIf { it.isHeld }?.release()
        wifi?.takeIf { it.isHeld }?.release()
        wake = null
        wifi = null
        super.onDestroy()
    }

    /** Takes both locks once; a repeated start only refreshes the notification. */
    private fun acquire() {
        if (wake == null) {
            wake = (getSystemService(Context.POWER_SERVICE) as PowerManager)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "papercut:cast")
                .apply { setReferenceCounted(false); acquire() }
        }
        if (wifi == null) {
            @Suppress("DEPRECATION") // Still honoured for media streaming (Media3 uses it too).
            val mode = WifiManager.WIFI_MODE_FULL_HIGH_PERF
            wifi = (applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager)
                .createWifiLock(mode, "papercut:cast")
                .apply { setReferenceCounted(false); acquire() }
        }
    }

    private fun notification(title: String, stop: String, channel: String): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, channel.ifEmpty { title }, NotificationManager.IMPORTANCE_LOW),
        )
        val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        val stopIntent = PendingIntent.getService(
            this, 0, Intent(this, CastService::class.java).setAction(ACTION_STOP), flags,
        )
        val builder = Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.papercut_cast)
            .setContentTitle(title)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setOngoing(true)
            .setShowWhen(false)
            .addAction(
                Notification.Action.Builder(
                    Icon.createWithResource(this, R.drawable.papercut_cast), stop, stopIntent,
                ).build(),
            )
        packageManager.getLaunchIntentForPackage(packageName)?.let { open ->
            builder.setContentIntent(PendingIntent.getActivity(this, 0, open, flags))
        }
        if (Build.VERSION.SDK_INT >= 31) {
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        }
        return builder.build()
    }

    companion object {
        const val ACTION_STOP = "io.papercut.cast.STOP"
        const val EXTRA_TITLE = "title"
        const val EXTRA_STOP = "stop"
        const val EXTRA_CHANNEL = "channel"
        const val CHANNEL_ID = "papercut-cast"
        const val NOTIFICATION_ID = 0x0ca57

        /** Set by the plugin: tells Rust the user tapped Stop. */
        @Volatile
        var onStop: (() -> Unit)? = null

        /**
         * Starts or refreshes the service. Throws if Android refuses a foreground
         * start (the app is in the background on Android 12+).
         */
        fun start(context: Context, title: String, stop: String, channel: String) {
            context.startForegroundService(
                Intent(context, CastService::class.java)
                    .putExtra(EXTRA_TITLE, title)
                    .putExtra(EXTRA_STOP, stop)
                    .putExtra(EXTRA_CHANNEL, channel),
            )
        }

        fun stop(context: Context) {
            onStop = null
            context.stopService(Intent(context, CastService::class.java))
        }
    }
}
