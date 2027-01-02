package fyi.slot.konkr

import fyi.slot.konkr.SleepWork.Kind
import fyi.slot.konkr.SleepWork.Net
import org.junit.Assert.assertEquals
import org.junit.Test

class SleepWorkTest {
    private var net = Net.INTERNET
    private val told = mutableListOf<String>()
    private val board: SleepWork.Board = SleepWork.Board({ net }) { told += answer() }
    private fun answer(): String = board.status()
    private fun busy(vararg words: String) =
        """{"apiVersion":1,"busy":true,"work":[${words.joinToString(",") { "\"$it\"" }}]}"""
    private val idle = """{"apiVersion":1,"busy":false,"work":[]}"""

    @Test
    fun nothingToSendLetsTheHandheldSleep() {
        assertEquals(idle, answer())
        assertEquals(emptyList<String>(), told)
    }

    @Test
    fun aSaveAndItsStateKeepTheWifiUntilBothAreSent() {
        board.begin(Kind.SAVE)
        // The file's copy hands over to the upload: never a moment without.
        board.begin(Kind.SAVE)
        board.end(Kind.SAVE)
        assertEquals(busy("save"), answer())
        board.end(Kind.SAVE)
        assertEquals(idle, answer())
        // Told once each way, the new state already there to read.
        assertEquals(listOf(busy("save"), idle), told)
    }

    @Test
    fun aLostNetworkEndsTheWaitAndItsReturnStartsItAgain() {
        board.begin(Kind.DOWNLOAD)
        net = Net.NONE
        board.networkChanged()
        net = Net.LOCAL
        board.networkChanged()
        assertEquals(listOf(busy("download"), idle, busy("download")), told)
    }

    @Test
    fun aRommServerAtHomeNeedsNoInternetButRetroAchievementsDoes() {
        net = Net.LOCAL
        board.set(mapOf(Kind.ACHIEVEMENTS to true, Kind.CACHE to true))
        assertEquals(idle, answer())
        board.begin(Kind.SAVE)
        assertEquals(busy("save"), answer())
        net = Net.INTERNET
        board.networkChanged()
        assertEquals(busy("save", "achievements", "cache"), answer())
    }

    @Test
    fun theUnlocksSeenAgainAndAgainAreToldOnce() {
        repeat(5) { board.set(mapOf(Kind.ACHIEVEMENTS to true, Kind.CACHE to false)) }
        repeat(5) { board.set(mapOf(Kind.ACHIEVEMENTS to false, Kind.CACHE to false)) }
        assertEquals(listOf(busy("achievements"), idle), told)
    }

    @Test
    fun aWorkEndedTwiceDoesNotHideTheNextOne() {
        board.end(Kind.SAVE)
        board.begin(Kind.SAVE)
        assertEquals(busy("save"), answer())
    }
}
