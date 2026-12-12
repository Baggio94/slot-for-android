package fyi.slot.konkr

import java.io.File
import java.security.MessageDigest

/** No Android dependencies: update decisions are independently regression tested. */
internal object SlotUpdatePolicy {
    const val DAY_MS = 24L * 60 * 60 * 1000
    const val RETRY_MS = 30L * 60 * 1000

    fun due(now: Long, lastSuccess: Long, lastFailure: Long): Boolean =
        (lastSuccess <= 0 || now < lastSuccess || now - lastSuccess >= DAY_MS) &&
            (lastFailure <= 0 || now < lastFailure || now - lastFailure >= RETRY_MS)

    internal data class Version(val major: Int, val minor: Int, val patch: Int,
                                val pre: List<String>?)

    fun parse(raw: String): Version? {
        val normal = raw.removePrefix("v").trim()
        val match = Regex("""^(\d+)\.(\d+)\.(\d+)(?:-([A-Za-z0-9.-]+))?$""")
            .matchEntire(normal) ?: return null
        val nums = (1..3).map { match.groupValues[it].toIntOrNull() ?: return null }
        return Version(nums[0], nums[1], nums[2],
            match.groupValues[4].takeIf { it.isNotEmpty() }?.split('.', '-'))
    }

    fun newer(candidate: String, installed: String): Boolean {
        val a = parse(candidate) ?: return false
        val b = parse(installed) ?: return false
        for (comparison in listOf(a.major.compareTo(b.major),
            a.minor.compareTo(b.minor), a.patch.compareTo(b.patch))) {
            if (comparison != 0) return comparison > 0
        }
        if (a.pre == null) return b.pre != null
        if (b.pre == null) return false
        // beta10 must sort AFTER beta2, not before it lexicographically.
        val pieces = Regex("""(?<=\D)(?=\d)|(?<=\d)(?=\D)""")
        val left = a.pre.flatMap { it.split(pieces) }
        val right = b.pre.flatMap { it.split(pieces) }
        for (i in 0 until maxOf(left.size, right.size)) {
            val l = left.getOrNull(i) ?: return false
            val r = right.getOrNull(i) ?: return true
            val ln = l.toIntOrNull()
            val rn = r.toIntOrNull()
            val result = when {
                ln != null && rn != null -> ln.compareTo(rn)
                ln != null -> -1
                rn != null -> 1
                else -> l.compareTo(r, ignoreCase = true)
            }
            if (result != 0) return result > 0
        }
        return false
    }

    /** Releases are tagged vX.Y.Z on Baggio94/slot-for-android. */
    private const val REPO = "slot-for-android"
    private val TAG = Regex("""^v(\d+\.\d+\.\d+(?:-[A-Za-z0-9.-]+)?)$""")

    fun releasePage(url: String): Boolean =
        url.startsWith("https://github.com/Baggio94/$REPO/releases/")

    fun assetPath(path: String): Boolean =
        path.startsWith("/Baggio94/$REPO/releases/download/")

    /** The version a release tag names, or null for any other tag. */
    fun tagVersion(tag: String): String? = TAG.matchEntire(tag)?.groupValues?.get(1)

    /** 1 for the release's APK, 0 for anything else. */
    fun apkRank(name: String, version: String): Int =
        if (name == "slot-for-android-$version-arm64.apk") 1 else 0

    /** The digest must still match when a downloaded APK is reused.
     * Keep reads bounded even if the cached file changes while being read. */
    fun matchesApk(file: File, expected: String, maxBytes: Long): Boolean = try {
        if (!expected.matches(Regex("[0-9a-fA-F]{64}")) || !file.isFile ||
            file.length() !in 1025L..maxBytes) false
        else {
            val digest = MessageDigest.getInstance("SHA-256")
            var count = 0L
            file.inputStream().use { input ->
                val buffer = ByteArray(32 * 1024)
                while (true) {
                    val n = input.read(buffer)
                    if (n < 0) break
                    count += n
                    require(count <= maxBytes)
                    digest.update(buffer, 0, n)
                }
            }
            count > 1024 && digest.digest().joinToString("") {
                "%02x".format(it.toInt() and 255)
            }.equals(expected, ignoreCase = true)
        }
    } catch (_: Exception) { false }

    /** Public stable builds never fetch prerelease updates. */
    fun eligible(current: String, candidate: String, prerelease: Boolean): Boolean =
        ((!prerelease && parse(candidate)?.pre == null) || parse(current)?.pre != null) &&
            newer(candidate, current)
}

// Main-thread handoff: a temporary loss of focus does not consume a verified
// result. Launch at most once per explicit request. Starting a game cancels
// the automatic handoff, not the verified file.
internal class PendingUpdateInstall<T : Any> {
    private var pending: T? = null
    val hasPending: Boolean get() = pending != null
    fun offer(value: T) { pending = value }
    fun take(resumed: Boolean, focused: Boolean, playing: Boolean): T? {
        if (playing) {
            pending = null
            return null
        }
        if (!resumed || !focused) return null
        return pending.also { pending = null }
    }
}
