package fyi.slot.konkr

import android.content.Context
import android.util.AtomicFile
import android.util.Log
import org.json.JSONObject
import java.io.File

/**
 * The region of carts whose file name and header give none, learnt from the
 * dump the label search recognised (HomeCartLabels.withDumpRegion). The
 * library scan reads it as the cart's home_region, so the shelf draws the
 * cart of that region (a Famicom cart for a Japanese game) with the label
 * cut for it. Kept per file: a renamed or changed file is asked again.
 */
internal object DumpRegions {
    private const val TAG = "DumpRegions"
    private const val FILE = "dump-regions.json"
    private const val MAX = 20_000
    private var loaded: JSONObject? = null
    @Volatile private var changed = false

    private fun file(context: Context) = File(context.filesDir, FILE)

    @Synchronized
    private fun all(context: Context): JSONObject {
        loaded?.let { return it }
        val read = try {
            file(context).takeIf { it.isFile && it.length() < 4L * 1024 * 1024 }
                ?.let { JSONObject(it.readText(Charsets.UTF_8)) }
        } catch (_: Exception) { null } ?: JSONObject()
        loaded = read
        return read
    }

    /** The learnt region of a cart, or "" when none is known for this file. */
    @Synchronized
    fun of(context: Context, uri: String, size: Long, modified: Long): String {
        val row = all(context).optJSONObject(uri) ?: return ""
        if (row.optLong("size", -2) != size || row.optLong("modified", -2) != modified) return ""
        return row.optString("region")
    }

    @Synchronized
    fun remember(context: Context, uri: String, size: Long, modified: Long, region: String) {
        if (of(context, uri, size, modified) == region) return
        val all = all(context)
        if (all.length() >= MAX && !all.has(uri)) return
        all.put(uri, JSONObject().put("region", region).put("size", size).put("modified", modified))
        changed = true
        try {
            val atomic = AtomicFile(file(context))
            val out = atomic.startWrite()
            try {
                out.write(all.toString().toByteArray(Charsets.UTF_8))
                atomic.finishWrite(out)
            } catch (error: Exception) {
                atomic.failWrite(out)
                throw error
            }
        } catch (error: Exception) {
            Log.w(TAG, "Could not remember a cart's region", error)
        }
    }

    /** Whether a region was learnt since the last call: the library is then
     *  read again so the shelf redraws those carts. */
    fun takeChanged(): Boolean {
        if (!changed) return false
        changed = false
        return true
    }
}
