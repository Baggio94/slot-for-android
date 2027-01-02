package fyi.slot.konkr

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.util.AtomicFile
import android.util.Log
import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.AUTO_LABELS_PER_PULSE
import fyi.slot.konkr.MainActivity.Companion.LABEL_REQUEST
import fyi.slot.konkr.MainActivity.Companion.STUDIO_PICTURE_REQUEST
import fyi.slot.konkr.MainActivity.Companion.TAG
import java.io.ByteArrayOutputStream
import java.io.File

/* Cart labels: the automatic labels and Cart Studio's pictures. */

/** Label passes run on the carousel, never in a game. */
internal fun MainActivity.autoLabelsMayRun(): Boolean =
    resumed && !isDestroyed && !nativeIsPlaying()

internal fun MainActivity.requestArtworkRefresh() {
    manualArtworkRefresh.set(true)
    artworkRefreshRequested.set(true)
    startAutoCartLabels()
}

/** The slot. folder's labels are in: those still missing are looked for. */
internal fun MainActivity.folderArtworkIn() {
    uiHandler.removeCallbacks(labelsAfterFolder)
    startAutoCartLabels()
}

internal fun MainActivity.startAutoCartLabels() {
    if (!autoLabelsMayRun()) return
    // A new handheld's labels come from its slot. folder first; only
    // those it hasn't are searched for (3.0.1-beta11).
    if (!slotFolder.artworkSettled()) {
        Log.i("SlotAutoLabels", "Deferred: the slot. folder's labels are still coming in")
        uiHandler.removeCallbacks(labelsAfterFolder)
        uiHandler.postDelayed(labelsAfterFolder, 30_000L)
        return
    }
    if (!autoLabelsRunning.compareAndSet(false, true)) {
        // A short Studio visit may return before the previous worker exits.
        autoLabelsRestartRequested.set(true)
        if (!autoLabelsRunning.compareAndSet(false, true)) return
    }
    autoLabelsRestartRequested.set(false)
    try {
        autoLabelsWorker.execute {
            var anotherBatch = false
            var passesFinished = false
            val artworkRevision = PortableArtwork.revision()
            // Only a pass that has carts to look at shows or reports
            // anything: one that finds nothing to do stays silent, not
            // "LABELS 2/2" again from the last pass's count (beta41).
            AutoCartLabelDiagnostics.passBegins()
            if (autoLabelsChainBase < 0) {
                autoLabelsChainBase = AutoCartLabelDiagnostics.snapshot().saved
            }
            try {
                val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                val caps = manager?.getNetworkCapabilities(manager.activeNetwork)
                if (caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) != true) {
                    Log.i("SlotAutoLabels", "Deferred: Android default Internet network is not validated")
                    if (manualArtworkRefresh.get() && manualOfflineNotice.compareAndSet(false, true)) uiHandler.post {
                        if (!isDestroyed && resumed) SlotToast.makeText(this,
                            "Library scanned. Labels when online.", Toast.LENGTH_SHORT).show()
                    }
                    return@execute
                }
                // Exactly the production 1.2.0 callback: enqueue a
                // successful saved label for an idle carousel repaint.
                // Status/UI snapshots are completely separate.
                val keepGoing = { autoLabelsMayRun() }
                if (artworkRefreshRequested.getAndSet(false)) {
                    PortableArtwork.beginRefresh(applicationContext)
                    AutoCartLabels.resetForRefresh()
                    HomeCartLabels.resetForRefresh()
                    autoLabelsOwnPassDone = false
                    val shelves = CartStudioCatalog.games(applicationContext).map { it.platform }.toSet()
                    if (!SlotArtSet.refreshLibrary(applicationContext, shelves, keepGoing)) {
                        artworkRefreshRequested.set(true)
                        return@execute
                    }
                    ArtNames.forget()
                    val required = shelves.toMutableSet()
                    if (Systems.GB in required || Systems.GBC in required) { required.add(Systems.GB); required.add(Systems.GBC) }
                    manualCatalogueFailed.set(!SlotArtSet.hasFreshIndexes(applicationContext, required.toList()))
                }
                val savedLabel: (String) -> Unit = { uri ->
                    autoLabelUpdates.add(uri)
                    autoLabelsNeedSync.set(true)
                    labelsSinceCheckpoint++
                    // Overlap the first copy with scraping, not with game
                    // launch. At most one intermediate copy in flight.
                    if (labelsSinceCheckpoint >= 128 && artworkCheckpointRunning.compareAndSet(false, true)) {
                        labelsSinceCheckpoint = 0
                        slotFolder.syncArtwork(pull = false) { ok ->
                            if (!ok) autoLabelsNeedSync.set(true)
                            artworkCheckpointRunning.set(false)
                        }
                    }
                }
                // PICO-8 carts carry their labels: no network needed.
                Pico8Labels.fill(applicationContext, shouldContinue = keepGoing, onSaved = savedLabel)
                HomeCartLabels.announce(applicationContext)
                if (!autoLabelsOwnPassDone) {
                    // Both catalogue families precede slow external fallback.
                    val focus = ArtworkPriority.focus(applicationContext)
                    val platform = CartStudioCatalog.games(applicationContext)
                        .firstOrNull { it.uri == focus }?.platform
                    if (platform != null && platform in Systems.HOME_PLATFORMS) {
                        HomeCartLabels.fill(applicationContext, keepGoing, savedLabel, ownOnly = true)
                        AutoCartLabels.fill(applicationContext, keepGoing, savedLabel, ownOnly = true)
                    } else {
                        AutoCartLabels.fill(applicationContext, keepGoing, savedLabel, ownOnly = true)
                        HomeCartLabels.fill(applicationContext, keepGoing, savedLabel, ownOnly = true)
                    }
                    autoLabelsOwnPassDone = keepGoing()
                }
                // Existing permissive matching and paced sources.
                anotherBatch = AutoCartLabels.fill(applicationContext, keepGoing, savedLabel)
                anotherBatch = HomeCartLabels.fill(applicationContext, keepGoing, savedLabel) || anotherBatch
                passesFinished = keepGoing()
                // Carts whose region the label search learnt (DumpRegions):
                // the library is read again so the shelf draws their shell.
                if (DumpRegions.takeChanged()) uiHandler.post { if (!isDestroyed) rescanForRegions() }
            } catch (error: Exception) {
                Log.w("SlotAutoLabels", "Automatic artwork deferred", error)
            } finally {
                autoLabelsRunning.set(false)
                val recheck = autoLabelsRestartRequested.getAndSet(false)
                val report = AutoCartLabelDiagnostics.snapshot()
                val added = (report.saved - autoLabelsChainBase.coerceAtLeast(0)).coerceAtLeast(0)
                if (!anotherBatch && !recheck) autoLabelsChainBase = -1
                if (!anotherBatch || recheck || !autoLabelsMayRun()) autoLabelsOwnPassDone = false
                val progressKey = (report.checked.toLong() shl 32) or report.saved.toLong()
                if (anotherBatch && !recheck) {
                    // A batch that moved nothing on: only retries wait.
                    if (progressKey == autoLabelsLastProgress && !autoLabelsQuiet) {
                        autoLabelsQuiet = true
                        uiHandler.post {
                            if (hasAutoLabelIndicator) {
                                if (resumed && !isDestroyed && !nativeIsPlaying())
                                    autoLabelIndicator.finished(added)
                                else autoLabelIndicator.hide()
                            }
                        }
                    } else if (progressKey != autoLabelsLastProgress) autoLabelsQuiet = false
                    autoLabelsLastProgress = progressKey
                } else {
                    autoLabelsLastProgress = -1L
                    autoLabelsQuiet = false
                }
                if (!anotherBatch && !recheck && report.total > 0
                        && AutoCartLabelDiagnostics.passLooked) {
                    Log.i("SlotAutoLabels",
                        "ART_SUMMARY examined=${report.checked}/${report.total} " +
                            "saved=${report.saved} not_found=${report.notFound} " +
                            "network_error=${report.networkError} " +
                            "invalid_artwork=${report.invalidArtwork} " +
                            "other_error=${report.otherError}")
                    uiHandler.post {
                        if (hasAutoLabelIndicator) {
                            if (resumed && !isDestroyed && !nativeIsPlaying())
                                autoLabelIndicator.finished(added)
                            else autoLabelIndicator.hide()
                        }
                    }
                } else if (!anotherBatch && !recheck) {
                    // No indexed ROMs or network yet: never leave an
                    // old spinner visible while the worker is stopped.
                    uiHandler.post {
                        if (hasAutoLabelIndicator) autoLabelIndicator.hide()
                    }
                }
                if (PortableArtwork.revision() != artworkRevision) autoLabelsNeedSync.set(true)
                // Keep changes together through the retry chain; a pause
                // already has its normal outgoing sync. Only the artwork
                // directories are walked after a completed search.
                val finished = passesFinished && !anotherBatch && !recheck &&
                    !artworkRefreshRequested.get()
                if (finished) {
                    AutoCartLabels.clearOwnPass()
                    HomeCartLabels.clearOwnPass()
                }
                if (finished && !isDestroyed) {
                    val manual = manualArtworkRefresh.getAndSet(false)
                    val serial = manualRefreshSerial.get()
                    val dirty = autoLabelsNeedSync.getAndSet(false)
                    val complete: (Boolean) -> Unit = { ok ->
                        if (!ok) autoLabelsNeedSync.set(true)
                        if (manual && !isDestroyed) try {
                            // BIOS reconciliation was queued before the scan.
                            biosLoader.execute {
                                uiHandler.post {
                                    if (!isDestroyed && resumed && !manualArtworkRefresh.get() &&
                                        manualRefreshSerial.get() == serial) {
                                        val errors = report.networkError + report.otherError
                                        // The same task rail completes with a green check.
                                        // A partial scan or failed sync must not show success.
                                        when {
                                            !ok -> TaskPill.problem("FOLDER SYNC PENDING")
                                            manualScanPartial.get() -> TaskPill.problem("LIBRARY SCAN INCOMPLETE")
                                            manualBiosFailed.get() -> TaskPill.problem("BIOS FOLDER UNAVAILABLE")
                                            manualCatalogueFailed.get() || errors > 0 -> TaskPill.problem("SOME LABELS UNCHECKED")
                                            else -> TaskPill.confirm("LIBRARY UPDATED", repeat = true)
                                        }
                                    }
                                }
                            }
                        } catch (_: java.util.concurrent.RejectedExecutionException) { }
                    }
                    if (dirty) slotFolder.syncArtwork(pull = autoLabelsMayRun(), asked = manual, finished = complete)
                    else complete(true)
                }
                if ((anotherBatch || recheck) && autoLabelsMayRun()) {
                    // A pause between bounded batches prevents continuous
                    // ROM reads and leaves the carousel's render thread free.
                    // Wait until the earliest bounded network/DAT
                    // retry is due. Fresh unchecked ROMs follow one
                    // second after the previous batch.
                    uiHandler.postDelayed({ startAutoCartLabels() },
                        AutoCartLabels.nextBatchDelayMs())
                }
            }
        }
    } catch (_: java.util.concurrent.RejectedExecutionException) {
        autoLabelsRunning.set(false)
    }
}

/** A frontend's game started without its label: that one label, from
 *  slot.'s own set, once the game runs. A player who only starts games from
 *  a frontend never waits on the carousel, where the passes run. */
internal fun MainActivity.fetchFrontendLabel(uri: String) {
    if (cartLabelFile(uri).exists()) return
    uiHandler.postDelayed({
        if (isDestroyed) return@postDelayed
        try {
            autoLabelsWorker.execute {
                try {
                    if (!slotFolder.artworkSettled() || cartLabelFile(uri).exists()) return@execute
                    val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                    val caps = manager?.getNetworkCapabilities(manager.activeNetwork)
                    if (caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) != true) return@execute
                    val saved: (String) -> Unit = { autoLabelUpdates.add(it); autoLabelsNeedSync.set(true) }
                    AutoCartLabels.fill(applicationContext, { !isDestroyed }, saved, ownOnly = true, only = uri)
                    HomeCartLabels.fill(applicationContext, { !isDestroyed }, saved, ownOnly = true, only = uri)
                } catch (error: Exception) {
                    Log.w("SlotAutoLabels", "Frontend game's label deferred", error)
                }
            }
        } catch (_: java.util.concurrent.RejectedExecutionException) { }
    }, FRONTEND_LABEL_DELAY_MS)
}

/** The game's own start first. */
private const val FRONTEND_LABEL_DELAY_MS = 2_000L

internal fun MainActivity.publishAutoLabelsWhenIdle() {
    // Straight to the shelf, which draws them one per frame once it's
    // still: waiting here for a quiet carousel left labels off the shelf
    // until slot. restarted, for players who keep browsing or editing
    // carts (RetroPup's video, 2026-11-16).
    if (autoLabelUpdates.isEmpty()) return
    repeat(AUTO_LABELS_PER_PULSE) {
        val uri = autoLabelUpdates.poll() ?: return@repeat
        nativeReloadCartLabel(uri)
    }
    wakeCarouselRender()
}

internal fun MainActivity.cartLabelFile(romUri: String): File =
    CartLabelPaths.file(filesDir, romUri)

/** X on a cart opened the native Cart Studio: fetch its pictures. */
internal fun MainActivity.requestStudioArt() {
    val uri = nativePollCartLabelUri() ?: return
    studioArtWorker.execute {
        val art = ownStudioArt(uri)
        nativeStudioArt(uri, art.first, art.second, 0, "")
    }
}

/** A cart's own real label (as the automatic labels prepare it) and logo. */
internal fun MainActivity.ownStudioArt(uri: String): Pair<ByteArray?, ByteArray?> =
        try {
            val platform = CartStudioCatalog.games(applicationContext).firstOrNull { it.uri == uri }
            // The names Search game... searches, for the systems it may borrow from.
            val group = if (platform?.platform in Systems.HOME_PLATFORMS) listOfNotNull(platform?.platform)
                else listOf(Systems.GB, Systems.GBC, Systems.GBA)
            group.forEach { SlotArtSet.writeNames(applicationContext, it) }
            when {
                platform == null -> null to null
                platform.platform in Systems.HOME_PLATFORMS -> HomeCartLabels.studioArt(applicationContext, uri)
                else -> AutoCartLabels.studioArt(applicationContext, platform)
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Cart Studio art unavailable", error)
            null to null
        }

/** Search game... picked a game (kind 1): that game's label for the cart. */
internal fun MainActivity.requestStudioGameArt(kind: Int) {
    val request = nativePollCartLabelUri() ?: return
    val parts = request.split('\t')
    if (parts.size < 4) return
    val (uri, platform, crc, name) = parts
    studioArtWorker.execute {
        var real: ByteArray? = null
        var logo: ByteArray? = null
        try {
            val target = CartStudioCatalog.games(applicationContext).firstOrNull { it.uri == uri }
            val entries = SlotArtSet.entries(applicationContext, platform, crc)
            if (target != null && entries != null) {
                logo = entries.firstOrNull { it.type == "wheel" }
                    ?.let { SlotArtSet.file(applicationContext, it) }?.let(SlotArtSet::toPng)
                real = if (target.platform in Systems.HOME_PLATFORMS) {
                    HomeCartLabels.studioGameLabel(applicationContext, uri, entries)
                } else {
                    entries.firstOrNull { it.type == "support-texture" }
                        ?.let { SlotArtSet.file(applicationContext, it) }?.let(SlotArtSet::toPng)
                        ?.let { AutoCartLabels.cropPhysicalCartLabel(it, target.platform) }
                }
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Another game's label unavailable", error)
        }
        nativeStudioArt(uri, real, logo, kind, name)
    }
}

/** Picture...: the Android picker, for the cart being edited. */
internal fun MainActivity.requestStudioPicture() {
    val uri = nativePollCartLabelUri() ?: return
    pendingStudioPictureUri = uri
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
        addCategory(Intent.CATEGORY_OPENABLE)
        type = "image/*"
    }
    @Suppress("DEPRECATION")
    try {
        returnFromSlotChild = true
        startActivityForResult(intent, STUDIO_PICTURE_REQUEST)
    } catch (error: Exception) {
        returnFromSlotChild = false
        pendingStudioPictureUri = null
        nativeExternalReturn()
        nativeStudioArt(uri, null, null, 2, "")
        SlotToast.makeText(this, "Couldn't open your pictures.", Toast.LENGTH_SHORT).show()
    }
}

/** A picture the player chose: at most 2048 px, as PNG; opaque in the
 *  first slot (a whole label), with transparency in the second (a logo). */
internal fun MainActivity.studioPicture(cart: String, picture: Uri) {
    studioArtWorker.execute {
        var opaque: ByteArray? = null
        var transparent: ByteArray? = null
        try {
            val bytes = contentResolver.openInputStream(picture)?.use { input ->
                val out = java.io.ByteArrayOutputStream()
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    val n = input.read(buffer)
                    if (n < 0) break
                    if (out.size() + n > 24 * 1024 * 1024) error("Picture too large")
                    out.write(buffer, 0, n)
                }
                out.toByteArray()
            }
            if (bytes != null) {
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
                var sample = 1
                while (maxOf(bounds.outWidth, bounds.outHeight) / sample > 2048) sample *= 2
                val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size,
                    BitmapFactory.Options().apply { inSampleSize = sample; inPreferredConfig = Bitmap.Config.ARGB_8888 })
                if (bitmap != null) {
                    try {
                        val pixels = IntArray(bitmap.width * bitmap.height)
                        bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
                        val clear = bitmap.hasAlpha() && pixels.any { (it ushr 24) < 250 }
                        val out = java.io.ByteArrayOutputStream()
                        if (bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)) {
                            if (clear) transparent = out.toByteArray() else opaque = out.toByteArray()
                        }
                    } finally {
                        bitmap.recycle()
                    }
                }
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Cart Studio picture unreadable", error)
        }
        nativeStudioArt(cart, opaque, transparent, 2, "")
    }
}

internal fun MainActivity.setStudioOverrides(json: String): Int =
    nativeSetLibrary(json).also {
        if (it >= 0) shelfCarts = it
    }

internal fun MainActivity.openCartLabelPicker() {
    val selected = nativePollCartLabelUri()
    if (selected.isNullOrBlank()) {
        SlotToast.makeText(this, "Select a cartridge first.", Toast.LENGTH_SHORT).show()
        return
    }
    pendingCartLabelUri = selected
    openVisualPicker(LABEL_REQUEST)
}

internal fun MainActivity.removeSelectedCartLabel() {
    val selected = nativePollCartLabelUri() ?: return
    val file = cartLabelFile(selected)
    if (file.exists() && !file.delete()) {
        SlotToast.makeText(this, "Couldn't remove this label.", Toast.LENGTH_LONG).show()
        return
    }
    nativeReloadCartLabel(selected)
    SlotToast.makeText(this, "Custom label removed.", Toast.LENGTH_SHORT).show()
}

internal fun MainActivity.importCartLabel(source: Uri, romUri: String) {
    try {
        // Only standalone PNG artwork: not a ROM/BIOS folder or a
        // serialized game state. Decode bounds before storing it.
        val bytes = contentResolver.openInputStream(source)?.use { stream ->
            val output = ByteArrayOutputStream()
            val chunk = ByteArray(8192)
            while (true) {
                val count = stream.read(chunk)
                if (count < 0) break
                if (output.size() + count > 2 * 1024 * 1024) {
                    throw IllegalArgumentException("Cartridge label exceeds 2 MiB")
                }
                output.write(chunk, 0, count)
            }
            output.toByteArray()
        } ?: throw IllegalArgumentException("Cannot open label image")
        val signature = byteArrayOf(-119, 80, 78, 71, 13, 10, 26, 10)
        require(bytes.size >= 8 && bytes.copyOfRange(0, 8).contentEquals(signature)) {
            "Labels must be a PNG up to 2048 × 2048."
        }
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        require(bounds.outWidth in 1..2048 && bounds.outHeight in 1..2048) {
            "Labels must be a PNG up to 2048 × 2048."
        }
        val target = cartLabelFile(romUri)
        target.parentFile?.mkdirs()
        val atomic = AtomicFile(target)
        val output = atomic.startWrite()
        try {
            output.write(bytes)
            atomic.finishWrite(output)
        } catch (error: Exception) {
            atomic.failWrite(output)
            throw error
        }
        nativeReloadCartLabel(romUri)
        SlotToast.makeText(this, "Label updated.", Toast.LENGTH_SHORT).show()
    } catch (error: Exception) {
        SlotLog.e(TAG, "Could not import cartridge label", error)
        SlotToast.makeText(this, error.message?.takeIf { it.startsWith("Labels must") }
            ?: "Couldn't import this label.", Toast.LENGTH_LONG).show()
    }
}
