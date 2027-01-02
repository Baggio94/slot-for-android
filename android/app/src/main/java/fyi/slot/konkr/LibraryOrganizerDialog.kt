package fyi.slot.konkr

import android.app.Dialog
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView
import android.text.Editable
import android.text.TextWatcher
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * The games of one collection: every game of the library, searchable, in the
 * collection or not (Shelves > X on a collection > Games). Library metadata,
 * not file management. Use the same theme, key mapping and labels as slot.'s
 * native pages. The catalog is loaded on a worker; the long list uses recycled
 * rows and a search field, never one view per ROM.
 */
internal class LibraryOrganizerDialog(
    private val activity: MainActivity,
    target: JSONObject,
    private val request: (String) -> String?,
    private val finished: (Boolean, Boolean) -> Unit
) {
    private data class Row(val label: String, val value: String = "", val run: () -> Unit)
    private data class Game(val key: String, val title: String, val systemName: String)
    private val collection = target.optString("id")
    private var data = JSONObject()
    private var games = emptyList<Game>()
    private var rows = emptyList<Row>()
    private var changed = false
    private var sharedChanged = false
    private var busy = false
    private var closed = false
    private var completed = false
    private var selected = 0
    private var query = ""
    /** The search field has the focus (Up from the first game, beta20). */
    private var searching = false
    private val worker = Executors.newSingleThreadExecutor { task ->
        Thread(task, "slot-library-organizer").apply { priority = Thread.MIN_PRIORITY }
    }
    private lateinit var root: LinearLayout
    private lateinit var list: ListView
    private lateinit var status: TextView
    private lateinit var search: EditText
    private lateinit var header: LinearLayout
    private lateinit var adapter: BaseAdapter
    private lateinit var footerHints: LinearLayout
    private lateinit var footerNotice: TextView
    private var feedbackEpoch = 0

    private fun footerFeedback(message: String) {
        if (closed || !::footerNotice.isInitialized) return
        val epoch=++feedbackEpoch
        footerHints.animate().cancel()
        footerNotice.animate().cancel()
        footerNotice.text=message.uppercase(java.util.Locale.ROOT)
        footerNotice.alpha=0f
        footerNotice.visibility=View.VISIBLE
        footerHints.animate().alpha(0f).setDuration(100).withEndAction {
            if (!closed && epoch==feedbackEpoch) {
                footerNotice.animate().alpha(1f).setDuration(180).start()
                footerNotice.postDelayed({
                    if (!closed && epoch==feedbackEpoch) {
                        footerNotice.animate().alpha(0f).setDuration(180).withEndAction {
                            if (!closed && epoch==feedbackEpoch) {
                                footerNotice.visibility=View.INVISIBLE
                                footerHints.animate().alpha(1f).setDuration(150).start()
                            }
                        }.start()
                    }
                }, 2180L)
            }
        }.start()
    }
    private fun px(value: Int) = SlotUi.menuPixel(activity, value)
    private fun label(text: String, size: Int, color: Int = SlotUi.menuInk) =
        SlotUi.label(activity, text, size.toFloat(), color).apply {
            setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, px(size).toFloat())
        }

    private val dialog = object : Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen) {
        override fun dispatchKeyEvent(event: KeyEvent): Boolean {
            val key = SlotKeys.menuCode(event)
            // The keyboard's own keys (delete, enter) reach the search field.
            if (key == SlotKeys.NONE) return if (searching) super.dispatchKeyEvent(event) else true
            val down = event.action == KeyEvent.ACTION_DOWN
            val first = down && event.repeatCount == 0
            return when (key) {
                KeyEvent.KEYCODE_BUTTON_B, KeyEvent.KEYCODE_BACK -> {
                    // B in the search field goes back to the list first.
                    if (first) { if (searching) leaveSearch() else if (!busy) dismiss() }
                    true
                }
                KeyEvent.KEYCODE_BUTTON_START -> {
                    if (first && !busy) dismiss()
                    true
                }
                KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN,
                KeyEvent.KEYCODE_BUTTON_L1, KeyEvent.KEYCODE_BUTTON_R1 -> {
                    if (down && !busy && searching) {
                        // Down from the search field: the first game.
                        if (key == KeyEvent.KEYCODE_DPAD_DOWN || key == KeyEvent.KEYCODE_BUTTON_R1) leaveSearch()
                    } else if (down && !busy && key == KeyEvent.KEYCODE_DPAD_UP && selected == 0) {
                        // Up from the first game reaches the search field
                        // (Siham, 2026-12-04: it could only go down).
                        enterSearch()
                    } else if (down && !busy) {
                        val delta = when (key) {
                            KeyEvent.KEYCODE_DPAD_UP -> -1
                            KeyEvent.KEYCODE_DPAD_DOWN -> 1
                            KeyEvent.KEYCODE_BUTTON_L1 -> -6
                            else -> 6
                        }
                        move(delta)
                    }
                    true
                }
                KeyEvent.KEYCODE_BUTTON_A -> {
                    if (first && !busy) {
                        if (searching) enterSearch() else rows.getOrNull(selected)?.run?.invoke()
                    }
                    true
                }
                else -> super.dispatchKeyEvent(event)
            }
        }
    }

    /** The collection's games, by portable name. */
    private fun members(): Set<String> {
        val all = data.optJSONArray("collections") ?: JSONArray()
        val games = (0 until all.length()).mapNotNull { all.optJSONObject(it) }
            .firstOrNull { it.optString("id") == collection }?.optJSONArray("games") ?: JSONArray()
        return (0 until games.length()).map { games.optString(it) }.toSet()
    }
    private fun cmd(action: String, vararg args: Pair<String, Any>): JSONObject =
        JSONObject().put("action", action).apply { args.forEach { (k, v) -> put(k, v) } }

    fun show() {
        root = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(SlotUi.menuBackground)
            setPadding(px(32), px(20), px(32), px(9))
        }
        header = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        root.addView(header, LinearLayout.LayoutParams(-1, -2))
        search = EditText(activity).apply {
            typeface = SlotUi.font(activity)
            setTextColor(SlotUi.menuInk)
            setHintTextColor(SlotUi.menuMuted)
            hint = "Search games"
            isSingleLine = true
            visibility = View.GONE // until the games are here
            setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, px(16).toFloat())
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {
                    query = s?.toString().orEmpty()
                    selected = 0
                    if (!busy && !closed) refreshRows()
                }
                override fun afterTextChanged(s: Editable?) {}
            })
        }
        root.addView(search, LinearLayout.LayoutParams(-1, -2))
        status = label("Loading library…", 14, SlotUi.menuMuted).apply {
            setPadding(px(8), px(5), px(8), px(5))
        }
        root.addView(status, LinearLayout.LayoutParams(-1, -2))
        list = ListView(activity).apply {
            divider = null
            setSelector(ColorDrawable(Color.TRANSPARENT))
            isFocusableInTouchMode = true
            cacheColorHint = Color.TRANSPARENT
        }
        adapter = object : BaseAdapter() {
            override fun getCount() = rows.size
            override fun getItem(position: Int) = rows[position]
            override fun getItemId(position: Int) = position.toLong()
            override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
                val row = convertView as? LinearLayout ?: LinearLayout(activity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(px(5), px(4), px(14), px(4))
                    minimumHeight = px(52)
                    addView(label("", 20).apply {
                        maxLines = 2
                        ellipsize = TextUtils.TruncateAt.END
                    }, LinearLayout.LayoutParams(0, -2, 1f))
                    addView(label("", 16, SlotUi.menuInk).apply {
                        gravity = Gravity.END
                        maxLines = 2
                        ellipsize = TextUtils.TruncateAt.END
                        setPadding(px(10), 0, 0, 0)
                    }, LinearLayout.LayoutParams(-2, -2))
                }
                val item = rows[position]
                (row.getChildAt(0) as TextView).apply {
                    text = item.label.uppercase(java.util.Locale.ROOT)
                    alpha = if(position == selected && !searching) 1f else .72f
                }
                (row.getChildAt(1) as TextView).apply {
                    text = item.value.uppercase(java.util.Locale.ROOT)
                    alpha = if(position == selected && !searching) 1f else .72f
                }
                row.background = SlotUi.rowBackground(activity, position == selected && !searching)
                return row
            }
        }
        list.adapter = adapter
        list.setOnItemClickListener { _, _, position, _ ->
            if (!busy) { selected = position; rows.getOrNull(position)?.run?.invoke() }
        }
        root.addView(list, LinearLayout.LayoutParams(-1, 0, 1f))
        val footer = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
        }
        for ((key, word) in listOf("A" to "Select", "B" to "Back", "START" to "Close")) {
            footer.addView(SlotUi.nativeHint(activity, key, word).apply {
                setOnClickListener {
                    if (!busy) when (key) {
                        "A" -> rows.getOrNull(selected)?.run?.invoke()
                        else -> dialog.dismiss()
                    }
                }
            }, LinearLayout.LayoutParams(0, px(32), 1f))
        }
        footerHints=footer
        val footerFrame=android.widget.FrameLayout(activity)
        footerFrame.addView(footer, android.widget.FrameLayout.LayoutParams(-1,-1))
        footerNotice=label("",14).apply {
            gravity=Gravity.CENTER
            isSingleLine=true
            ellipsize=TextUtils.TruncateAt.END
            setPadding(px(12),0,px(12),0)
            background=android.graphics.drawable.GradientDrawable().apply {
                setColor(if (android.graphics.Color.red(SlotUi.menuBackground)>128) 0x18202226 else 0x24FFFFFF)
                cornerRadius=px(16).toFloat()
            }
            visibility=View.INVISIBLE
            alpha=0f
        }
        footerFrame.addView(footerNotice,android.widget.FrameLayout.LayoutParams(-2,px(25),Gravity.CENTER).apply {
            leftMargin=px(4)
            rightMargin=px(4)
        })
        root.addView(footerFrame,LinearLayout.LayoutParams(-1,px(32)))
        dialog.setContentView(root)
        dialog.setOnDismissListener {
            closed = true
            if (!busy) complete()
        }
        dialog.show()
        dialog.window?.apply {
            setLayout(-1, -1)
            setBackgroundDrawable(ColorDrawable(SlotUi.menuBackground))
            addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN)
            decorView.systemUiVisibility = activity.window.decorView.systemUiVisibility
            setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
        }
        read(cmd("snapshot", "catalog" to true), true)
    }

    private fun complete() {
        if (completed) return
        completed = true
        worker.shutdown()
        finished(changed, sharedChanged)
    }

    private fun read(command: JSONObject, catalog: Boolean = false) {
        if (busy || closed) return
        busy = true
        status.text = if (catalog) "LOADING LIBRARY…" else "SAVING…"
        status.visibility = View.VISIBLE
        worker.execute {
            val result = try { JSONObject(request(command.toString()) ?: "{}") }
                catch (_: Exception) { JSONObject().put("error", "Library organizer unavailable") }
            activity.runOnUiThread {
                busy = false
                changed = changed || result.optBoolean("changed")
                sharedChanged = sharedChanged || result.optBoolean("sharedChanged")
                if (closed || activity.isDestroyed) { complete(); return@runOnUiThread }
                if (result.has("error") || !result.has("data")) {
                    status.text = result.optString("error", "Library organizer unavailable")
                    status.visibility = View.VISIBLE
                    footerFeedback(status.text.toString())
                    return@runOnUiThread
                }
                data = result.optJSONObject("data") ?: JSONObject()
                if (catalog) {
                    val a = result.optJSONArray("games") ?: JSONArray()
                    games = (0 until a.length()).mapNotNull { a.optJSONObject(it) }.map {
                        Game(it.optString("key"), it.optString("title"), it.optString("systemName"))
                    }.sortedBy { it.title.lowercase(java.util.Locale.ROOT) }
                }
                status.visibility = View.GONE
                if (!closed) {
                    render()
                    if (!catalog && result.optBoolean("changed")) {
                        footerFeedback(if(command.optBoolean("enabled",true)) "Added to collection" else "Removed from collection")
                    }
                }
            }
        }
    }

    private fun enterSearch() {
        searching = true
        search.requestFocus()
        search.setSelection(search.text.length)
        (activity.getSystemService(android.content.Context.INPUT_METHOD_SERVICE) as? android.view.inputmethod.InputMethodManager)
            ?.showSoftInput(search, android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT)
        adapter.notifyDataSetChanged()
    }

    private fun leaveSearch() {
        searching = false
        (activity.getSystemService(android.content.Context.INPUT_METHOD_SERVICE) as? android.view.inputmethod.InputMethodManager)
            ?.hideSoftInputFromWindow(search.windowToken, 0)
        selected = 0
        list.requestFocus()
        list.setSelection(0)
        adapter.notifyDataSetChanged()
    }

    private fun move(delta: Int) {
        if (rows.isEmpty()) return
        selected = (selected + delta).coerceIn(0, rows.lastIndex)
        list.requestFocus()
        list.setSelection(selected)
        adapter.notifyDataSetChanged()
    }

    private fun render() {
        header.removeAllViews()
        header.addView(SlotUi.menuHeader(activity, "Collection Games"))
        search.visibility = View.VISIBLE
        if (search.text.toString() != query) search.setText(query)
        refreshRows()
        list.requestFocus()
    }

    private fun refreshRows() {
        if (!::adapter.isInitialized) return
        val members = members()
        rows = games.distinctBy { it.key }
            .filter { query.isBlank() || it.title.contains(query, true) || it.systemName.contains(query, true) }
            .map { game ->
                val included = game.key in members
                Row(game.title, if (included) "Included" else game.systemName) {
                    read(cmd("membership", "id" to collection, "key" to game.key, "enabled" to !included))
                }
            }.ifEmpty { listOf(Row("Nothing here") {}) }
        selected = selected.coerceIn(0, rows.lastIndex)
        adapter.notifyDataSetChanged()
        list.setSelection(selected)
    }
}
