package io.papercut.librarytransfer

import android.app.Activity
import android.net.ConnectivityManager
import android.os.Build
import android.os.SystemClock
import app.tauri.plugin.JSObject
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

@InvokeArg
class ObserveArgs { lateinit var onState: Channel }

@InvokeArg
class NetworkIdentityArgs { lateinit var interfaceName: String }

/**
 * One service's discovery state. Each service type has its own slot, so the cast
 * picker's browse never cuts off a library-transfer browse or advertisement, and
 * each keeps its own id order and cleanup wait.
 */
private class Slot {
    var discovery: TransferDiscovery? = null
    var latestId = 0L
    var pending: DiscoveryArgs? = null
    var cleanupDeadline = 0L
}

@TauriPlugin
class LibraryTransferPlugin(private val activity: Activity) : Plugin(activity) {
    private var channel: Channel? = null
    private var stopped = false
    private val slots = mutableMapOf<String, Slot>()

    /** Return an opaque handle for the selected network, including manual connections without NSD. */
    @Command
    fun networkIdentity(invoke: Invoke) {
        val name = invoke.parseArgs(NetworkIdentityArgs::class.java).interfaceName
        val identity = try {
            activity.getSystemService(ConnectivityManager::class.java)?.let {
                networkForInterface(it, name)?.networkHandle?.toString()
            }
        } catch (_: SecurityException) { null }
        val result = JSObject()
        if (identity != null) result.put("identity", identity)
        invoke.resolve(result)
    }

    @Command
    fun discoveryStart(invoke: Invoke) = activity.runOnUiThread {
        invoke.resolve(JSObject().put("state", startDiscovery(invoke.parseArgs(DiscoveryArgs::class.java))))
    }

    internal fun startDiscovery(args: DiscoveryArgs): String {
        if (Build.VERSION.SDK_INT < 34) return "unsupported"
        if (args.service !in SERVICES) return "unavailable"
        val slot = slots.getOrPut(args.service) { Slot() }
        if (stopped || args.id <= 0 || args.id < slot.latestId) return "unavailable"
        slot.latestId = args.id
        slot.pending = args
        slot.cleanupDeadline = SystemClock.elapsedRealtime() + 5_000
        slot.discovery?.stop()
        return if (slot.discovery?.released == false) "starting" else beginDiscovery(slot)
    }

    private fun beginDiscovery(slot: Slot): String {
        val args = slot.pending ?: return "unavailable"
        slot.pending = null
        return TransferDiscovery(activity, args, activity.mainExecutor).also { slot.discovery = it }.start()
    }

    @Command
    fun discoveryPoll(invoke: Invoke) = activity.runOnUiThread {
        val target = invoke.parseArgs(DiscoveryId::class.java)
        invoke.resolve(JSObject().put("events", pollDiscovery(target.id, target.service)))
    }

    internal fun pollDiscovery(id: Long, service: String = TRANSFER): org.json.JSONArray {
        val slot = slots[service] ?: return org.json.JSONArray()
        slot.pending?.takeIf { it.id == id }?.let {
            val state = when {
                SystemClock.elapsedRealtime() >= slot.cleanupDeadline -> { slot.pending = null; "unavailable" }
                slot.discovery?.released == false -> return org.json.JSONArray()
                else -> beginDiscovery(slot)
            }
            if (state != "starting") return org.json.JSONArray().put(JSObject().put("kind", "error").put("state", state))
        }
        return if (slot.discovery?.args?.id == id) slot.discovery!!.poll() else org.json.JSONArray()
    }

    @Command
    fun discoveryStop(invoke: Invoke) = activity.runOnUiThread {
        val target = invoke.parseArgs(DiscoveryId::class.java)
        stopDiscovery(target.id, target.service)
        invoke.resolve()
    }

    internal fun stopDiscovery(id: Long, service: String = TRANSFER) {
        val slot = slots[service] ?: return
        if (slot.pending?.id == id) slot.pending = null
        if (slot.discovery?.args?.id == id) slot.discovery?.stop()
    }

    @Command
    fun observe(invoke: Invoke) {
        channel = invoke.parseArgs(ObserveArgs::class.java).onState
        channel?.sendObject(stopped)
        invoke.resolve()
    }

    // onPause also fires for permission prompts. Only stop when actually hidden.
    override fun onStop() {
        if (!activity.isChangingConfigurations) {
            stopped = true
            slots.values.forEach { it.pending = null; it.discovery?.stop() }
            channel?.sendObject(true)
        }
    }

    override fun onResume() {
        stopped = false
        channel?.sendObject(false)
    }
}
