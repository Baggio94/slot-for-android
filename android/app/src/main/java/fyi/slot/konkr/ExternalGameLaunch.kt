package fyi.slot.konkr

import android.content.Intent

internal object ExternalGameLaunch {
    const val ACTION = "fyi.slot.konkr.action.PLAY_GAME"
    const val EXTRA_GAME_ID = "fyi.slot.konkr.extra.GAME_ID"
    const val EXTRA_RETURN_PACKAGE = "fyi.slot.konkr.extra.RETURN_PACKAGE"
    const val EXTRA_RETURN_ACTIVITY = "fyi.slot.konkr.extra.RETURN_ACTIVITY"
    private const val MAX_GAME_ID_BYTES = 4096

    fun gameId(intent: Intent?): String? =
        parse(intent?.action, intent?.extras?.get(EXTRA_GAME_ID))

    fun parse(action: String?, value: Any?): String? {
        if (action != ACTION) return null
        val id = (value as? String)?.trim() ?: return null
        return id.takeIf {
            it.isNotEmpty() && it.toByteArray(Charsets.UTF_8).size <= MAX_GAME_ID_BYTES &&
                it.none { character -> Character.isISOControl(character) }
        }
    }

    fun returnPackage(intent: Intent?): String? {
        return parseReturnPackage(intent?.extras?.get(EXTRA_RETURN_PACKAGE))
    }

    fun parseReturnPackage(value: Any?): String? {
        val value = value as? String
        val packageName = value?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        return packageName.takeIf {
            it.length <= 255 &&
                it.none { character -> Character.isISOControl(character) } &&
                it.all { character -> character.isLetterOrDigit() || character == '.' || character == '_' }
        }
    }

    fun returnActivity(intent: Intent?): String? =
        parseReturnActivity(returnPackage(intent), intent?.extras?.get(EXTRA_RETURN_ACTIVITY))

    fun parseReturnActivity(packageName: String?, value: Any?): String? {
        val activityName = (value as? String)?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        return activityName.takeIf {
                packageName != null && it.startsWith("$packageName.") &&
                    it.length <= 255 &&
                    it.none { character -> Character.isISOControl(character) } &&
                    it.all { character ->
                        character.isLetterOrDigit() || character == '.' || character == '_' || character == '$'
                    }
        }
    }
}
