package fyi.slot.konkr

import android.app.AlertDialog
import android.app.Dialog
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.text.InputFilter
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
import java.util.UUID
import java.util.concurrent.Executors

/**
 * Library metadata, not file management. Use the same theme, key mapping and
 * labels as slot.'s native pages. The catalog is loaded on a worker; long
 * lists use recycled rows and a search field, never one view per ROM.
 */
internal class LibraryOrganizerDialog(
    private val activity: MainActivity,
    target: JSONObject,
    private val request: (String) -> String?,
    private val finished: (Boolean, Boolean) -> Unit
) {
    private data class Page(val kind: String, val key: String = "")
    private data class Row(val label: String, val value: String = "", val run: () -> Unit)
    private data class Game(val key: String, val title: String, val system: String, val systemName: String)
    private val stack = ArrayDeque<Page>()
    private var page = Page(target.optString("page", "home"), target.optString("id", target.optString("key")))
    private var data = JSONObject()
    private var scopes = JSONObject()
    private var games = emptyList<Game>()
    private var systems = emptyList<Pair<String, String>>()
    private var wallpapers = emptyList<String>()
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
                    if (first) { if (searching) leaveSearch() else back() }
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
                    } else if (down && !busy && key == KeyEvent.KEYCODE_DPAD_UP && selected == 0
                        && search.visibility == View.VISIBLE) {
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

    private fun array(name: String): JSONArray = data.optJSONArray(name) ?: JSONArray()
    private fun values(name: String): Set<String> = array(name).let { a ->
        (0 until a.length()).mapNotNull { a.optString(it).takeIf(String::isNotEmpty) }.toSet()
    }
    private fun collections(): List<JSONObject> = array("collections").let { a ->
        (0 until a.length()).mapNotNull { a.optJSONObject(it) }
    }
    private fun collection(id: String) = collections().firstOrNull { it.optString("id") == id }
    private fun members(c: JSONObject): Set<String> {
        val a = c.optJSONArray("games") ?: JSONArray()
        return (0 until a.length()).map { a.optString(it) }.toSet()
    }
    private fun title(key: String) = games.firstOrNull { it.key == key }?.title ?: key.substringAfterLast('/')
    private fun systemTitle(key: String) = systems.firstOrNull { it.first == key }?.second ?: key
    private fun isShared(category: String) = scopes.optBoolean(category, category == "collections")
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
            visibility = View.GONE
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
                        "B" -> back()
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

    private fun read(command: JSONObject, catalog: Boolean = false, after: () -> Unit = {}) {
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
                scopes = result.optJSONObject("scopes") ?: JSONObject()
                if (catalog) {
                    val a = result.optJSONArray("games") ?: JSONArray()
                    games = (0 until a.length()).mapNotNull { a.optJSONObject(it) }.map {
                        Game(it.optString("key"), it.optString("title"), it.optString("system"), it.optString("systemName"))
                    }.sortedBy { it.title.lowercase(java.util.Locale.ROOT) }
                    val wp=result.optJSONArray("wallpapers") ?: JSONArray()
                    wallpapers=(0 until wp.length()).map { wp.optString(it) }.filter { it.isNotBlank() }
                    val s = result.optJSONArray("systems") ?: JSONArray()
                    systems = (0 until s.length()).mapNotNull { s.optJSONObject(it) }.map {
                        it.optString("key") to it.optString("name")
                    }
                }
                status.visibility = View.GONE
                if (catalog) selected = when (page.kind) {
                    "hide_game" -> 1
                    "membership" -> if (collections().isEmpty()) 1 else 2
                    else -> 0
                }
                after()
                if (!closed) {
                    render()
                    if (!catalog && result.optBoolean("changed")) {
                        val notice=when(command.optString("action")) {
                            "create" -> "Collection created"
                            "rename" -> "Collection renamed"
                            "delete" -> "Collection removed"
                            "membership" -> if(command.optBoolean("enabled",true)) "Added to collection" else "Removed from collection"
                            "hide_game","hide_system","hide_collection" -> if(command.optBoolean("enabled",true)) "Hidden" else "Restored"
                            "wallpaper" -> "Wallpaper saved"
                            "scope" -> "Preference saved"
                            else -> "Saved"
                        }
                        footerFeedback(notice)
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

    private fun open(next: Page) {
        stack.addLast(page)
        page = next
        selected = 0
        searching = false
        query = ""
        render()
    }

    private fun back() {
        if (busy) return
        if (stack.isEmpty()) { dialog.dismiss(); return }
        page = stack.removeLast()
        selected = 0
        searching = false
        query = ""
        render()
    }

    private fun render() {
        header.removeAllViews()
        val heading = when (page.kind) {
            "collections" -> "Collections"
            "collection" -> collection(page.key)?.optString("name") ?: "Collection"
            "membership" -> "Add to Collection"
            "hide_game" -> "Hide Game"
            "system" -> systemTitle(page.key)
            "hidden_games" -> "Hidden Games"
            "hidden_systems" -> "Hidden Systems"
            "hidden_collections" -> "Hidden Collections"
            "scope" -> "Library Preferences"
            "wallpaper" -> "Collection Wallpaper"
            "add_games" -> "Collection Games"
            "all_games" -> "Hide Games"
            else -> "Collections & Visibility"
        }
        header.addView(SlotUi.menuHeader(activity, heading))
        val searchable = page.kind == "add_games" || page.kind == "all_games" || page.kind == "hidden_games"
        search.visibility = if (searchable) View.VISIBLE else View.GONE
        if (search.text.toString() != query) search.setText(query)
        refreshRows()
        list.requestFocus()
    }

    private fun refreshRows() {
        if (!::adapter.isInitialized) return
        val out = ArrayList<Row>()
        fun add(label: String, value: String = "", run: () -> Unit) { out.add(Row(label, value, run)) }
        val hiddenGames = values("hidden_games")
        val hiddenSystems = values("hidden_systems")
        val hiddenCollections = values("hidden_collections")
        val all = collections()
        val p = page
        when (p.kind) {
            "home" -> {
                add("Collections", all.size.toString()) { open(Page("collections")) }
                add("Hide Games") { open(Page("all_games")) }
                add("Hidden Games", hiddenGames.size.toString()) { open(Page("hidden_games")) }
                add("Hidden Systems", hiddenSystems.size.toString()) { open(Page("hidden_systems")) }
                add("Hidden Collections", hiddenCollections.size.toString()) { open(Page("hidden_collections")) }
                add("Library Preferences") { open(Page("scope")) }
            }
            "collections" -> {
                add("New Collection", "+") { askName(null, null) }
                for (c in all) {
                    val id = c.optString("id")
                    val value = if (id in hiddenCollections) "Hidden" else "${members(c).size} games"
                    add(c.optString("name"), value) { open(Page("collection", id)) }
                }
            }
            "collection" -> collection(p.key)?.let { c ->
                val id = p.key
                val hidden = id in hiddenCollections
                add("Games", members(c).size.toString()) { open(Page("add_games", id)) }
                add("Rename") { askName(c, null) }
                add("Sort", if(c.isNull("game_order")) "Alphabetical" else "Custom Order") {
                    read(cmd("alphabetical","id" to id))
                }
                add("Wallpaper") {open(Page("wallpaper",id))}
                add("Move Earlier") { read(cmd("move", "id" to id, "direction" to -1)) }
                add("Move Later") { read(cmd("move", "id" to id, "direction" to 1)) }
                add(if (hidden) "Show Collection" else "Hide Collection") {
                    read(cmd("hide_collection", "id" to id, "enabled" to !hidden))
                }
                add("Delete Collection") {
                    val confirm=SlotModalDialog(activity,"DELETE COLLECTION","Only the collection is removed. All games, saves and artworks stay.")
                    confirm.addButton("DELETE") {
                        confirm.dismiss()
                        read(cmd("delete","id" to id)) {
                            if(stack.isNotEmpty()) page=stack.removeLast() else page=Page("collections")
                            selected=0
                        }
                    }
                    confirm.setLegend("B" to "Back","A" to "Select")
                    confirm.show()
                }
            }
            "wallpaper" -> {
                for ((mode,label) in listOf("general" to "General","none" to "None","slot" to "slot.")) {
                    add(label) {read(cmd("wallpaper","id" to p.key,"mode" to mode))}
                }
                for (file in wallpapers) add(file) {read(cmd("wallpaper","id" to p.key,"mode" to "file","file" to file))}
            }
            "membership" -> {
                add(title(p.key), "Game") {}
                add("New Collection", "+") { askName(null, p.key) }
                for (c in all) {
                    val id = c.optString("id")
                    val included = p.key in members(c)
                    add(c.optString("name"), if (included) "Included" else "Add") {
                        read(cmd("membership", "id" to id, "key" to p.key, "enabled" to !included))
                    }
                }
            }
            "hide_game" -> {
                val hidden = p.key in hiddenGames
                add(title(p.key), if (hidden) "Hidden" else "Visible") {}
                add(if (hidden) "Show Game" else "Hide Game") {
                    read(cmd("hide_game", "key" to p.key, "enabled" to !hidden)) { dialog.dismiss() }
                }
                add("Add to Collection") { open(Page("membership", p.key)) }
            }
            "system" -> {
                val hidden = p.key in hiddenSystems
                add(if (hidden) "Show System" else "Hide System", if (hidden) "Hidden" else "Visible") {
                    read(cmd("hide_system", "key" to p.key, "enabled" to !hidden)) { dialog.dismiss() }
                }
                add("Manage Library") { open(Page("home")) }
            }
            "hidden_systems" -> {
                for ((key, name) in systems) {
                    val hidden = key in hiddenSystems
                    add(name, if (hidden) "Hidden" else "Visible") {
                        read(cmd("hide_system", "key" to key, "enabled" to !hidden))
                    }
                }
            }
            "hidden_collections" -> {
                for (id in hiddenCollections) {
                    add(collection(id)?.optString("name") ?: "Unavailable collection", "Show") {
                        read(cmd("hide_collection", "id" to id, "enabled" to false))
                    }
                }
            }
            "scope" -> {
                for ((category, name) in listOf("collections" to "Collections", "hidden_games" to "Hidden Games",
                    "hidden_systems" to "Hidden Systems", "hidden_collections" to "Hidden Collections")) {
                    val shared = isShared(category)
                    add(name, if (shared) "Shared" else "This Device") {
                        val confirm=SlotModalDialog(activity,"CHANGE STORAGE","Switch to ${if (shared) "This Device" else "Shared"}? Both sets of preferences are preserved. Nothing is copied or deleted.")
                        confirm.addButton("SWITCH") {
                            confirm.dismiss()
                            read(cmd("scope","category" to category,"enabled" to !shared))
                        }
                        confirm.setLegend("B" to "Back","A" to "Select")
                        confirm.show()
                    }
                }
            }
            "hidden_games", "all_games", "add_games" -> {
                val memberSet = collection(p.key)?.let(::members).orEmpty()
                val keys = if (p.kind == "hidden_games") hiddenGames else games.map { it.key }.toSet()
                val known = games.filter { it.key in keys }.distinctBy { it.key }
                val unavailable = if (p.kind == "hidden_games") keys - known.map { it.key }.toSet() else emptySet()
                for (game in known + unavailable.map { Game(it, title(it), "", "") }) {
                    if (query.isNotBlank() && !game.title.contains(query, true) && !game.systemName.contains(query, true)) continue
                    val enabled = if (p.kind == "add_games") game.key in memberSet else game.key in hiddenGames
                    val value = if (p.kind == "add_games") {
                        if (enabled) "Included" else game.systemName
                    } else if (enabled) "Hidden" else if (game.system in hiddenSystems) "System hidden" else game.systemName
                    add(game.title, value) {
                        if (p.kind == "add_games") read(cmd("membership", "id" to p.key, "key" to game.key, "enabled" to !enabled))
                        else read(cmd("hide_game", "key" to game.key, "enabled" to !enabled))
                    }
                }
            }
        }
        if (out.isEmpty()) add("Nothing here", "") {}
        rows = out
        selected = selected.coerceIn(0, rows.lastIndex)
        adapter.notifyDataSetChanged()
        list.setSelection(selected)
    }

    private fun askName(existing: JSONObject?, key: String?) {
        val prompt=SlotModalDialog(activity,if(existing==null) "NEW COLLECTION" else "RENAME COLLECTION","")
        val input=prompt.addInput("NAME","Collection name").apply {
            isSingleLine=true
            filters=arrayOf(InputFilter.LengthFilter(32))
            setText(existing?.optString("name").orEmpty())
            selectAll()
        }
        var saved=false
        val save={
            val name=input.text.toString().trim()
            if(name.isBlank()) prompt.setError("Enter a collection name")
            else if(!saved) {
                saved=true
                val command=if(existing==null) cmd("create","id" to UUID.randomUUID().toString(),"name" to name)
                else cmd("rename","id" to existing.optString("id"),"name" to name)
                if(key!=null) command.put("key",key)
                prompt.dismiss()
                read(command)
            }
        }
        // Confirmed on the keyboard: saved, as with SAVE.
        SlotUi.onKeyboardDone(input) { save() }
        prompt.addButton("SAVE") { save() }
        prompt.setLegend("B" to "Back","A" to "Select")
        prompt.show()
    }
}
