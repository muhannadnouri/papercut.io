package io.papercut.cast

import android.app.Activity
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

/** Notification text from the frontend (already translated) and the Stop callback. */
@InvokeArg
class StartArgs {
    var title: String = ""
    var stop: String = ""
    var channel: String = ""
    var onStop: Channel? = null
}

/** Rust-only bridge to `CastService`; the WebView never calls it. */
@TauriPlugin
class CastPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun start(invoke: Invoke) {
        val args = invoke.parseArgs(StartArgs::class.java)
        if (args.title.isEmpty() || listOf(args.title, args.stop, args.channel).any { it.length > 200 }) {
            invoke.reject("Invalid notification text")
            return
        }
        val channel = args.onStop
        CastService.onStop = { channel?.send(JSObject()) }
        try {
            CastService.start(activity.applicationContext, args.title, args.stop, args.channel)
            invoke.resolve()
        } catch (err: Exception) {
            CastService.onStop = null
            invoke.reject(err.message ?: "Could not keep casting in the background")
        }
    }

    @Command
    fun stop(invoke: Invoke) {
        CastService.stop(activity.applicationContext)
        invoke.resolve()
    }
}
