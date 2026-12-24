package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Test

class DownloadServiceTest {
    @Test fun theNotificationSaysHowFarTheBatchIs() {
        assertEquals("Game 3 of 12 · 40%", DownloadService.words(intArrayOf(2, 12, 40)))
        assertEquals("Game 1 of 12", DownloadService.words(intArrayOf(0, 12, -1)))
        assertEquals("Game 12 of 12 · 100%", DownloadService.words(intArrayOf(12, 12, 100)))
        assertEquals("40%", DownloadService.words(intArrayOf(0, 1, 40)))
        assertEquals("", DownloadService.words(intArrayOf(0, 1, -1)))
    }
}
