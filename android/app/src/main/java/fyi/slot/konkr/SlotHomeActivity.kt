package fyi.slot.konkr

import android.os.Bundle

/**
 * slot. as the Home app: slot. itself, in an activity of its own, as ES-DE's
 * Home entry is (MainActivityHomeApp). Android keeps it alone in its home
 * task (singleInstance), out of the recent apps. Its name is the one Android
 * and the RG Rotate's Quick Launcher remember as the Home app. slot.'s icon
 * starts MainActivity: the one that came second brings back the one running
 * and goes (SlotHome).
 *
 * On the RG Rotate it has no window animations (Theme.Slot.Home), as ES-DE's:
 * Quickstep's icons no longer stay over slot. (3.5.0-beta30). Elsewhere it
 * keeps slot.'s own (Theme.Slot): Android 14 on the Retroid Pocket Classic
 * slides slot. in and out around an Android game without them (Siham
 * 2026-12-12).
 */
class SlotHomeActivity : MainActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        if (!RgRotate.device) setTheme(R.style.Theme_Slot)
        super.onCreate(savedInstanceState)
    }
}
