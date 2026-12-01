package app.pulse.android

import android.content.Context
import android.content.SharedPreferences
import android.os.Handler
import android.os.Looper
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * Likes and playlists, the same on every device signed in to your account (the desktop app
 * too). Each like and each playlist is sent on its own when it changes, with when it changed;
 * the server keeps the newest change of each, removals included. Main thread only.
 */
object Sync {
    private lateinit var prefs: SharedPreferences
    /** Changed here and not sent yet: key -> when (ms). Kept on the phone, so nothing is lost offline. */
    private val pending = LinkedHashMap<String, Long>()
    private val main = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var running = false
    private val later = Runnable { run() }

    /** Ids the server accepts; anything else stays on this phone only. */
    private val KEY = Regex("""^(like|list):[A-Za-z0-9_:.\-]{1,150}$""")
    /** The server's limit per playlist; a bigger one stays on this phone only. */
    private const val MAX_SONGS = 5000

    fun likeKey(s: Song) = "like:" + Account.serverId(s)
    fun listKey(id: String) = "list:$id"

    fun load(context: Context) {
        prefs = context.getSharedPreferences("sync", Context.MODE_PRIVATE)
        runCatching { JSONObject(prefs.getString("pending", "{}")!!).let { o -> o.keys().forEach { pending[it] = o.getLong(it) } } }
        run()
    }

    /** A like or playlist changed on this phone. */
    fun touch(key: String) {
        if (!::prefs.isInitialized || Account.username == null || !KEY.matches(key)) return
        pending[key] = System.currentTimeMillis()
        savePending()
        main.removeCallbacks(later)
        main.postDelayed(later, 3000)
    }

    /** Just signed in: what's on this phone joins the account's library, then the account's comes down. */
    fun signedIn() {
        val now = System.currentTimeMillis()
        prefs.edit().putLong("since", 0).apply()
        for (s in Library.liked) likeKey(s).takeIf { KEY.matches(it) }?.let { pending.putIfAbsent(it, now) }
        for (p in Library.playlists) pending.putIfAbsent(listKey(p.id), now)
        savePending()
        run()
    }

    fun signedOut() {
        pending.clear()
        savePending()
        prefs.edit().remove("since").apply()
    }

    /** Sends what changed and gets what changed elsewhere. On opening Pulse, after changes, and on sign-in. */
    fun run() {
        if (!::prefs.isInitialized || Account.username == null || running) return
        running = true
        main.removeCallbacks(later)
        scope.launch {
            try {
                while (once()) Unit
            } catch (e: Exception) {
                // Offline or the server is busy: try again in a minute (changes stay saved).
                main.postDelayed(later, 60_000)
            } finally {
                running = false
            }
        }
    }

    /** One request (a big library goes in parts). True if there's more to send. */
    private suspend fun once(): Boolean {
        val changes = JSONArray()
        val sent = HashMap<String, Long>()
        var size = 0
        for ((key, at) in pending.entries.toList()) {
            val value = Library.syncValue(key)
            if ((value?.optJSONArray("tracks")?.length() ?: 0) > MAX_SONGS) {
                pending.remove(key)
                continue
            }
            val bytes = value?.toString()?.length ?: 4
            if (size > 0 && size + bytes > 1_000_000) break
            changes.put(JSONObject().put("key", key).put("at", at).put("value", value ?: JSONObject.NULL))
            sent[key] = at
            size += bytes
        }
        val since = prefs.getLong("since", 0)
        val reply = withContext(Dispatchers.IO) { Account.syncLibrary(since, changes) }
        // Done, unless it changed again while this was on its way.
        for ((key, at) in sent) if (pending[key] == at) pending.remove(key)
        savePending()
        val rows = reply.optJSONArray("changes") ?: JSONArray()
        for (i in 0 until rows.length()) {
            val r = rows.getJSONObject(i)
            val key = r.optString("key")
            if (key !in pending) Library.applySynced(key, r.optJSONObject("value"))
        }
        prefs.edit().putLong("since", reply.optLong("next")).apply()
        return pending.isNotEmpty() && sent.isNotEmpty()
    }

    private fun savePending() = prefs.edit().putString("pending", JSONObject(pending.toMap()).toString()).apply()
}
