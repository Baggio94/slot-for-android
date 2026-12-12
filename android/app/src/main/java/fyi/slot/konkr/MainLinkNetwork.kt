package fyi.slot.konkr

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.wifi.WifiManager
import android.os.Build
import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.TAG
import java.net.Inet4Address
import java.util.concurrent.atomic.AtomicBoolean

/* Wi-Fi for two handhelds: the link cable over the network and cart sharing. */

/** The LAN need not have Internet: the two handhelds only need the same Wi-Fi.
 *  Resolve the actual interface's IPv4 address, never use the default
 *  network's mobile/VPN address or a hardcoded 10.42.0.1 Linux radio. */
internal fun MainActivity.linkWifiAddress(): String? {
    val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return null
    for (network in cm.allNetworks) {
        val capabilities = cm.getNetworkCapabilities(network) ?: continue
        if (!capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
            capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) continue
        val links = cm.getLinkProperties(network) ?: continue
        val interfaceName = links.interfaceName ?: continue
        val iface = try {
            java.net.NetworkInterface.getByName(interfaceName)
        } catch (error: java.net.SocketException) {
            SlotLog.w(TAG, "Link Wi-Fi could not inspect interface $interfaceName", error)
            null
        } ?: continue
        val addresses = try {
            if (!iface.isUp) continue
            val values = mutableSetOf<String>()
            val registered = iface.inetAddresses
            while (registered.hasMoreElements()) {
                val address = registered.nextElement()
                if (address is Inet4Address) values.add(address.hostAddress)
            }
            values
        } catch (error: java.net.SocketException) {
            SlotLog.w(TAG, "Link Wi-Fi interface $interfaceName unavailable", error)
            continue
        }
        for (address in links.linkAddresses) {
            val ip = address.address
            if (ip is Inet4Address && !ip.isLoopbackAddress &&
                !ip.isLinkLocalAddress && !ip.isMulticastAddress &&
                !ip.isAnyLocalAddress && addresses.contains(ip.hostAddress)) {
                SlotLog.i(TAG, "Link Wi-Fi selected: interface=$interfaceName ipv4=${ip.hostAddress}")
                return ip.hostAddress
            }
        }
        SlotLog.w(TAG, "Link Wi-Fi skipped stale address on interface=$interfaceName")
    }
    SlotLog.w(TAG, "Link Wi-Fi could not find a live interface with a matching IPv4 address")
    return null
}

internal fun MainActivity.releaseShareMulticast() {
    val current = shareMulticastLock
    shareMulticastLock = null
    try { if (current?.isHeld == true) current.release() }
    catch (error: RuntimeException) { SlotLog.w(TAG, "Share multicast release failed", error) }
}

/** This handheld as its player named it in Android (Settings > About),
 *  for "From …" on the other one. */
internal fun MainActivity.shareName(): String =
    try { android.provider.Settings.Global.getString(contentResolver, android.provider.Settings.Global.DEVICE_NAME) }
    catch (_: Exception) { null }?.takeIf { it.isNotBlank() } ?: Build.MODEL

/** Cart share: the Wi-Fi's address with the multicast lock held, as for
 *  Multiplayer, kept while the native side says it needs it. */
internal fun MainActivity.requestShareWifi() {
    if (!resumed) { nativeShareNetworkError("Return to slot. to share a cart."); return }
    val address = linkWifiAddress()
    if (address == null) {
        nativeShareNetworkError("Connect both handhelds to the same Wi-Fi.")
        return
    }
    try {
        if (shareMulticastLock?.isHeld != true) {
            val manager = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
            val lock = manager.createMulticastLock("slot-cart-share")
            lock.setReferenceCounted(false)
            lock.acquire()
            shareMulticastLock = lock
        }
        nativeShareNetworkReady(address, shareName())
    } catch (error: Exception) {
        releaseShareMulticast()
        SlotLog.w(TAG, "Unable to acquire cart share discovery lock", error)
        nativeShareNetworkError("Couldn't look for other handhelds on this Wi-Fi.")
    }
}

/** A received cart's first launch with a save: which one it starts with. */
internal fun MainActivity.showShareSaveChoice() {
    val text = nativeShareChoiceText().orEmpty().split('\n')
    val from = text.getOrNull(0).orEmpty().ifBlank { "another handheld" }.take(40)
    val local = text.getOrNull(1) == "1"
    val title = text.getOrNull(2).orEmpty().take(60)
    var answered = false
    fun reply(choice: Int) {
        if (answered) return
        answered = true
        nativeShareSaveChoice(choice)
    }
    try {
        val dialog = SlotModalDialog(this, "SHARED CART",
            if (local) "$title came from $from with its save. Which save do you want to play?"
            else "$title came from $from with its save.",
            onDismiss = { reply(0) })
        if (local) dialog.addButton("KEEP MY SAVE") { reply(1); dialog.dismiss() }
        dialog.addButton("USE ${from.uppercase()}'S SAVE".take(40)) { reply(2); dialog.dismiss() }
        dialog.addButton("START FRESH") { reply(3); dialog.dismiss() }
        dialog.show()
    } catch (error: Exception) {
        SlotLog.w(TAG, "Cannot show the shared save choice", error)
        reply(0)
    }
}

internal fun MainActivity.releaseLinkMulticast() {
    val current = linkMulticastLock
    linkMulticastLock = null
    try { if (current?.isHeld == true) current.release() }
    catch (error: RuntimeException) { SlotLog.w(TAG, "Link multicast release failed", error) }
    releaseLinkLowLatency()
}

/** Wi-Fi power save holds packets for the next beacon (~100 ms), which
 *  stalls a lockstep link and pushes its input delay up. Keep the radio
 *  awake only while a Link session plays. */
internal fun MainActivity.holdLinkLowLatency(active: Boolean) {
    if (!active) { releaseLinkLowLatency(); return }
    if (linkLowLatencyLock != null) return
    try {
        val manager = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        val lock = manager.createWifiLock(
            WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "slot-link")
        lock.setReferenceCounted(false)
        lock.acquire()
        linkLowLatencyLock = lock
        SlotLog.i(TAG, "Link Wi-Fi low latency on")
    } catch (error: RuntimeException) {
        SlotLog.w(TAG, "Link Wi-Fi low latency unavailable", error)
    }
}

internal fun MainActivity.releaseLinkLowLatency() {
    val current = linkLowLatencyLock ?: return
    linkLowLatencyLock = null
    try { if (current.isHeld) current.release() }
    catch (error: RuntimeException) { SlotLog.w(TAG, "Link Wi-Fi lock release failed", error) }
}

/** The peer has proven possession of an installation-bound Ed25519 key
 * before this UI appears. A14 never trusts IPs or legacy lab flags.
 * Keys are remembered only by Rust after a verified ROM exchange.
 */
/** Internet host: hand the room code to WhatsApp, SMS or anything else.
 *  The code is also copied, so it can be pasted by hand. The room stays
 *  open while slot. is in the background (see Rust Input::Suspend). */
internal fun MainActivity.shareLinkCode() {
    val text = nativeLinkShareText() ?: return
    try {
        val clipboard = getSystemService(Context.CLIPBOARD_SERVICE)
            as android.content.ClipboardManager
        clipboard.setPrimaryClip(android.content.ClipData.newPlainText("slot. room code", text))
    } catch (error: Exception) {
        SlotLog.w(TAG, "Cannot copy the room code", error)
    }
    try {
        val send = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, text)
        }
        startActivity(Intent.createChooser(send, "Send the room code"))
    } catch (error: Exception) {
        SlotLog.w(TAG, "No app can share the room code", error)
        SlotToast.makeText(this, "Code copied. Send it to your friend.",
            Toast.LENGTH_LONG).show()
    }
}

internal fun MainActivity.showPeerCartridgeConsent() {
    if (!resumed || isDestroyed || isFinishing) {
        nativeLinkPeerRomDecision(0)
        return
    }
    val answered = AtomicBoolean(false)
    fun reply(choice: Int) {
        if (answered.compareAndSet(false, true)) nativeLinkPeerRomDecision(choice)
    }
    try {
        val peer = nativeLinkPeerLabel().orEmpty().take(36)
            .ifBlank { "UNRECOGNIZED DEVICE" }
        val dialog = SlotModalDialog(
            this,
            "LINK — SHARE CARTRIDGE",
            "Share this cartridge with $peer over Wi-Fi? " +
                "Only allow a console you trust.",
            onDismiss = { reply(0) }
        )
        dialog.addButton("CANCEL") { reply(0); dialog.dismiss() }
        dialog.addButton("ALLOW ONCE") { reply(1); dialog.dismiss() }
        dialog.addButton("ALWAYS ALLOW") { reply(2); dialog.dismiss() }
        dialog.show()
    } catch (error: Exception) {
        SlotLog.w(TAG, "Cannot show Slot peer permission", error)
        reply(0)
    }
}

internal fun MainActivity.requestLinkWifi() {
    if (!resumed) {
        nativeLinkNetworkError("Return to slot. before starting Multiplayer.")
        return
    }
    val address = linkWifiAddress()
    if (address == null) {
        nativeLinkNetworkError("Connect both consoles to the same Wi-Fi.")
        return
    }
    try {
        releaseLinkMulticast()
        val manager = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        val lock = manager.createMulticastLock("slot-multiplayer")
        lock.setReferenceCounted(false)
        lock.acquire()
        linkMulticastLock = lock
        // Lock must be held before the Rust discovery worker starts.
        nativeLinkNetworkReady(address)
    } catch (error: Exception) {
        releaseLinkMulticast()
        SlotLog.w(TAG, "Unable to acquire LAN discovery lock", error)
        nativeLinkNetworkError("Couldn't search for other consoles on this Wi-Fi.")
    }
}
