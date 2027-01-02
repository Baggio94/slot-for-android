package fyi.slot.konkr

import android.content.Intent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ExternalGameLaunchTest {
    @Test fun parsesOnlyValidSlotPlayRequests() {
        assertEquals("gba/pokemon emerald.gba", ExternalGameLaunch.parse(
            ExternalGameLaunch.ACTION, " gba/pokemon emerald.gba "))
        assertNull(ExternalGameLaunch.parse(Intent.ACTION_VIEW, "gba/pokemon emerald.gba"))
        assertNull(ExternalGameLaunch.parse(ExternalGameLaunch.ACTION, 4))
        assertNull(ExternalGameLaunch.parse(ExternalGameLaunch.ACTION, "   "))
        assertNull(ExternalGameLaunch.parse(ExternalGameLaunch.ACTION, "a".repeat(4097)))
        assertNull(ExternalGameLaunch.parse(ExternalGameLaunch.ACTION, "gba/\u0001rom.gba"))
    }

    @Test fun parsesOptionalReturnPackage() {
        assertEquals("com.example.frontend", ExternalGameLaunch.parseReturnPackage("com.example.frontend"))
        assertNull(ExternalGameLaunch.parseReturnPackage("com/example/invalid"))
        assertNull(ExternalGameLaunch.parseReturnPackage(4))
        assertEquals(
            "com.example.frontend.MainActivity",
            ExternalGameLaunch.parseReturnActivity(
                "com.example.frontend",
                "com.example.frontend.MainActivity"
            )
        )
        assertNull(ExternalGameLaunch.parseReturnActivity(
            "com.example.frontend",
            "com.example.other.MainActivity"
        ))
    }
}
