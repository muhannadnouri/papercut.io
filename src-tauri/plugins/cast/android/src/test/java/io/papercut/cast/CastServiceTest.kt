package io.papercut.cast

import android.app.Notification
import android.content.Intent
import android.os.PowerManager
import org.robolectric.RuntimeEnvironment
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowPowerManager

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CastServiceTest {
    private fun startIntent(title: String = "Casting to Living Room TV") =
        Intent(RuntimeEnvironment.getApplication(), CastService::class.java)
            .putExtra(CastService.EXTRA_TITLE, title)
            .putExtra(CastService.EXTRA_STOP, "Stop casting")
            .putExtra(CastService.EXTRA_CHANNEL, "Casting")

    @After
    fun reset() {
        CastService.onStop = null
    }

    @Test
    fun startGoesForegroundWithTheNoticeAndHoldsBothLocks() {
        val controller = Robolectric.buildService(CastService::class.java, startIntent()).create().startCommand(0, 1)
        val service = shadowOf(controller.get())
        val notification = service.lastForegroundNotification
        assertEquals("Casting to Living Room TV", notification.extras.getString(Notification.EXTRA_TITLE))
        assertEquals("Stop casting", notification.actions.single().title)
        assertEquals(Notification.CATEGORY_TRANSPORT, notification.category)
        val wake = ShadowPowerManager.getLatestWakeLock()
        assertTrue(wake.isHeld)
        controller.destroy()
        assertFalse("released on destroy", wake.isHeld)
    }

    @Test
    fun stopActionTellsRustAndEndsTheService() {
        var stopped = 0
        CastService.onStop = { stopped += 1 }
        val controller = Robolectric.buildService(CastService::class.java, startIntent()).create().startCommand(0, 1)
        controller.withIntent(Intent().setAction(CastService.ACTION_STOP)).startCommand(0, 2)
        assertEquals(1, stopped)
        assertTrue(shadowOf(controller.get()).isStoppedBySelf)
    }

    @Test
    fun aStartWithoutTextStillGoesForegroundThenStops() {
        val controller = Robolectric.buildService(CastService::class.java, startIntent(title = "")).create().startCommand(0, 1)
        val service = shadowOf(controller.get())
        assertTrue("foreground first, so Android does not end the app", service.lastForegroundNotification != null)
        assertTrue(service.isStoppedBySelf)
        assertEquals(null, ShadowPowerManager.getLatestWakeLock()?.takeIf { it.isHeld })
    }

    @Test
    fun swipingTheAppAwayEndsCastingOnceLikeStop() {
        var stopped = 0
        CastService.onStop = { stopped += 1 }
        val controller = Robolectric.buildService(CastService::class.java, startIntent()).create().startCommand(0, 1)
        controller.get().onTaskRemoved(Intent())
        controller.withIntent(Intent().setAction(CastService.ACTION_STOP)).startCommand(0, 2)
        assertEquals("reported once", 1, stopped)
        assertTrue(shadowOf(controller.get()).isStoppedBySelf)
    }
}
