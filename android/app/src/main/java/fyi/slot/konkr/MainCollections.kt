package fyi.slot.konkr

import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.TAG
import org.json.JSONArray
import org.json.JSONObject

/* Collections and the library organizer opened from the shelf. */

internal fun MainActivity.openLibraryOrganizer() {
    val target = runCatching { JSONObject(nativeOrganizerTarget() ?: "{}") }.getOrDefault(JSONObject())
    if (isDestroyed || isFinishing || nativeIsPlaying()) { nativeExternalReturn(); return }
    try {
        when (target.optString("page")) {
            "native_add" -> {
                applyNativeCollection(JSONObject().put("action","membership")
                    .put("id",target.getString("id")).put("keys",target.getJSONArray("keys")),
                    "Added to " + target.getString("name"))
                return
            }
            "native_new" -> { nameNativeCollection(target.getJSONArray("keys")); return }
            // A collection's page is slot.'s own (beta15): only its name needs Android's keyboard.
            "native_rename" -> { nameNativeCollection(JSONArray(), target.getString("id"), target.optString("name")); return }
            "native_edit" -> { applyNativeCollection(target.getJSONObject("command"),target.getString("notice")); return }
        }
        LibraryOrganizerDialog(this, target, { nativeOrganizerRequest(it) }) { changed, shared ->
            if (!isDestroyed) {
                nativeExternalReturn()
                if (changed) {
                    nativeTouchLibrary()
                    wakeCarouselRender()
                }
                if (shared) slotFolder.sync(pull = false)
            }
        }.show()
    } catch (error: Exception) {
        nativeExternalReturn()
        SlotLog.w(TAG, "Cannot open library organizer", error)
        SlotToast.makeText(this, "Couldn't open Collections.", Toast.LENGTH_SHORT).show()
    }
}

// The native picker owns gamepad navigation and artwork. Only the name
// entry needs Android's keyboard; all writes use the existing JNI organizer.
internal fun MainActivity.applyNativeCollection(command: JSONObject, message: String) {
    Thread({
        val result = runCatching { JSONObject(nativeOrganizerRequest(command.toString()) ?: "{}") }
            .getOrElse { JSONObject().put("error","Collection unavailable") }
        runOnUiThread {
            if (!isDestroyed) {
                nativeExternalReturn()
                if (result.optBoolean("changed")) nativeTouchLibrary()
                wakeCarouselRender()
                if (result.optBoolean("sharedChanged")) slotFolder.sync(pull = false)
                val notice = if (result.has("data") && !result.has("error")) message
                    else result.optString("error","Couldn't save collection.")
                nativeQueueCollectionToast(notice)
                wakeCarouselFor(8500L)
            }
        }
    }, "slot-collection-edit").start()
}

internal fun MainActivity.nameNativeCollection(keys: JSONArray, renameId: String? = null, oldName: String = "") {
    var submitted=false
    val prompt=SlotModalDialog(this,if (renameId == null) "NEW COLLECTION" else "RENAME COLLECTION","") {
        if (!submitted && !isDestroyed) {nativeExternalReturn();wakeCarouselRender()}
    }
    val input=prompt.addInput("NAME","Collection name").apply {
        isSingleLine=true
        filters=arrayOf(android.text.InputFilter.LengthFilter(32))
        if (oldName.isNotEmpty()) { setText(oldName); selectAll() }
    }
    val save={
        val name=input.text.toString().trim()
        if(name.isEmpty()) prompt.setError("Enter a collection name")
        else if (!submitted) {
            submitted=true
            prompt.dismiss()
            if (renameId != null) applyNativeCollection(JSONObject().put("action","rename")
                .put("id",renameId).put("name",name),"Renamed $name")
            else applyNativeCollection(JSONObject().put("action","create")
                .put("id",java.util.UUID.randomUUID().toString()).put("name",name).put("keys",keys),
                if (keys.length() == 0) "$name created" else "Added to $name")
        }
    }
    // Confirmed on the keyboard: saved, as with SAVE (Siham, 2026-12-04).
    SlotUi.onKeyboardDone(input) { save() }
    prompt.addButton("SAVE") { save() }
    prompt.setLegend("B" to "Back","A" to "Select")
    prompt.show()
}
