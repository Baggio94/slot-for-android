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
        val intent = Intent(ExternalGameLaunch.ACTION)
            .putExtra(ExternalGameLaunch.EXTRA_RETURN_PACKAGE, "com.example.frontend")

        assertEquals("com.example.frontend", ExternalGameLaunch.returnPackage(intent))
        assertNull(ExternalGameLaunch.returnPackage(
            Intent(ExternalGameLaunch.ACTION).putExtra(
                ExternalGameLaunch.EXTRA_RETURN_PACKAGE,
                "com/example/invalid"
            )
        ))
    }
}
