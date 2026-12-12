package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import fyi.slot.konkr.RetroArchStorage.Transfer
import fyi.slot.konkr.RetroArchStorage.TransferItem
import fyi.slot.konkr.RetroArchStorage.TransferPlan
import java.io.File
import java.util.Locale

/* Moving slot.'s saves and states into a RetroArch folder the player picks. */

/** RetroArch's per-core files slot. keeps privately, by kind. States are
 *  the auto-state and the manual slots (.state, .state1-9) that mirror
 *  the Polaroids, each with the picture RetroArch shows for it. */
internal fun RetroArchStorage.transferKind(name: String, states: Boolean): Boolean =
    if (states) Regex(".+\\.state(\\.auto|[1-9])?(\\.png)?").matches(name)
    else Systems.isSaveName(name) || name.endsWith(".rtc")

internal fun RetroArchStorage.planTransfer(context: Context, root: Uri, states: Boolean): TransferPlan {
    val base = File(context.filesDir, if (states) "States" else "Saves")
    val missing = mutableListOf<TransferItem>()
    val different = mutableListOf<TransferItem>()
    var same = 0
    for (core in CORES.sorted()) {
        val files = File(base, core).listFiles()?.filter { it.isFile }.orEmpty()
        for (file in files.sortedBy { it.name }) {
            val name = file.name
            if (name.startsWith(".") || !transferKind(name, states)) continue
            val item = TransferItem(core, file, states && !name.endsWith(".png"))
            val limit = if (item.state) MAX_STATE else MAX_SAVE
            if (file.length() !in 1L..limit.toLong()) continue
            try {
                val existing = readNamed(context, root, core, name, limit)
                when {
                    existing == null -> missing.add(item)
                    existing.contentEquals(file.readBytes()) -> same++
                    else -> different.add(item)
                }
            } catch (error: Exception) {
                SlotLog.w(TAG, "Folder transfer cannot compare $core/$name; treated as different", error)
                different.add(item)
            }
        }
    }
    return TransferPlan(root, states, missing, same, different)
}

/**
 * Copy slot.'s files into the folder in RetroArch's layout; its private
 * copies stay. Where the folder holds a different copy, `keepSlot` says
 * which one the folder keeps under the game's name; the other is written
 * beside it, untouched: the folder's as <file>.before-transfer-<date>,
 * slot.'s as <file>.slot-<date>. An unsupported RetroArch state is never
 * replaced. Runs on the game loader, so no launch syncs meanwhile.
 */
internal fun RetroArchStorage.applyTransfer(context: Context, plan: TransferPlan, keepSlot: Boolean): Transfer {
    val stamp = java.text.SimpleDateFormat("yyyyMMdd-HHmmss", Locale.ROOT)
        .format(java.util.Date())
    var copied = 0; var replaced = 0; var kept = 0; var failed = 0
    for (item in plan.missing) {
        try {
            writeSaf(context, plan.root, item.core, item.name, item.file.readBytes(), item.state,
                createOnly = true, backup = false)
            copied++
        } catch (error: Exception) {
            SlotLog.w(TAG, "Folder transfer skipped ${item.core}/${item.name}; kept in slot.", error)
            failed++
        }
    }
    for (item in plan.different) {
        try {
            val bytes = item.file.readBytes()
            if (keepSlot) {
                writeSaf(context, plan.root, item.core, item.name, bytes, item.state,
                    backupAs = "${item.name}.before-transfer-$stamp")
                replaced++
            } else {
                writeSaf(context, plan.root, item.core, "${item.name}.slot-$stamp", bytes,
                    item.state, createOnly = true, backup = false)
                // The folder's save wins: slot.'s own save state, from
                // before, must not bring slot.'s old save back over it
                // at the next start (amadeus12, 2026-11-15).
                if (!plan.states && Systems.isSaveName(item.name)) {
                    markFolderSave(context.filesDir, item.core, Systems.saveStem(item.name))
                }
                kept++
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Folder transfer skipped ${item.core}/${item.name}; both copies kept", error)
            failed++
        }
    }
    SlotLog.i(TAG, "Folder transfer (${if (plan.states) "states" else "saves"}): copied=$copied " +
        "same=${plan.same} replaced=$replaced kept=$kept failed=$failed")
    return Transfer(copied, plan.same, replaced, kept, failed)
}
