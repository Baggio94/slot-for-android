package fyi.slot.konkr

import android.content.Context
import android.os.Environment
import android.os.storage.StorageManager
import android.os.storage.StorageVolume
import android.system.Os
import android.system.OsConstants
import java.io.File
import java.util.concurrent.Executors

/**
 * The SD card taken out while a game reads a file on it: a Nintendo 64 HD
 * texture pack, a Super Nintendo MSU-1 soundtrack. Android ends any app that
 * still has a file of the card open: an interrupt first (which slot. ignores,
 * see nativeConfigure), then, five seconds later, a signal nothing survives.
 * The files are let go in between, and the game goes on without them.
 */
internal object CardPulled {
    private var watching = false

    /** Once for the app: the core reads those files with or without a window. */
    fun watch(context: Context) {
        if (watching) return
        watching = true
        val app = context.applicationContext
        val worker = Executors.newSingleThreadExecutor { Thread(it, "slot-card-pulled") }
        app.getSystemService(StorageManager::class.java)?.registerStorageVolumeCallback(worker,
            object : StorageManager.StorageVolumeCallback() {
                override fun onStateChanged(volume: StorageVolume) {
                    if (volume.state == Environment.MEDIA_EJECTING) volume.uuid?.let(::letGo)
                }
            })
    }

    /** The open files among [open] (number to path) a game reads on [card]. */
    fun heldByGame(open: Map<Int, String>, card: String): List<Int> = open.filterValues { link ->
        // what /proc says of a file deleted while it is open: still held
        val path = link.removeSuffix(" (deleted)")
        path.contains("/$card/", ignoreCase = true) &&
            (N64Textures.isPackName(path) || SOUNDTRACK.any { path.endsWith(it, ignoreCase = true) })
    }.keys.sorted()

    /** Every number that led to one of those files now leads to an empty
     *  one: the core still has it, and reads the end of the file. */
    private fun letGo(card: String) {
        val open = File("/proc/self/fd").list().orEmpty().mapNotNull { name ->
            val number = name.toIntOrNull() ?: return@mapNotNull null
            val path = try { Os.readlink("/proc/self/fd/$number") } catch (_: Exception) { return@mapNotNull null }
            number to path
        }.toMap()
        val held = heldByGame(open, card)
        if (held.isEmpty()) return
        try {
            val empty = Os.open("/dev/null", OsConstants.O_RDONLY, 0)
            try { held.forEach { Os.dup2(empty, it) } } finally { Os.close(empty) }
            SlotLog.i(MainActivity.TAG, "SD card taken out: ${held.size} files of the game let go")
        } catch (error: Exception) {
            SlotLog.w(MainActivity.TAG, "SD card taken out: the game's files not let go", error)
        }
    }

    private val SOUNDTRACK = listOf(".pcm", ".msu", ".msu1")
}
