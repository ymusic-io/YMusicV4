package io.ymusic.ymusicaccount

import kmpcommon.codePointCount

/**
 * The sign-up form's checks. For usernames and emails the same the service applies (`accounts/validate.ts`),
 * so most mistakes are caught before a captcha is spent on them; the service stays the authority. The password's are
 * the only ones it gets: the service sees its hash alone.
 */
object YmusicAccountRules {
    const val PASSWORD_MIN = 6
    const val NICKNAME_MIN = 2
    const val NICKNAME_MAX = 20
    private const val PASSWORD_MAX = 128

    private val USERNAME = Regex("^(?!\\.)(?!.*\\.\\.)[a-z0-9_.]{3,20}(?<!\\.)$")

    private val RESERVED = setOf(
        "admin", "administrator", "mod", "moderator", "ymix", "ymusic", "support", "help", "system",
        "root", "official", "staff", "team", "null", "undefined", "deleted",
    )

    private val COMMON_PASSWORDS = setOf(
        "password", "password1", "qwerty", "qwerty123", "qwertyuiop", "1234567890", "0987654321",
        "abc123", "abcd1234", "iloveyou", "1q2w3e4r", "1q2w3e", "1qaz2wsx", "zxcvbnm", "asdfgh",
        "asdfghjkl", "123qwe", "qwe123", "123123", "123321", "112233", "121212", "123abc", "aa123456",
        "a123456", "123456a", "admin123", "welcome", "sayang", "bismillah", "indonesia", "india123",
        "senha123", "contraseña",
    )

    /** JavaScript's `trim` strips these and every space separator. */
    private const val JS_OTHER_WHITESPACE = "\t\n\u000B\u000C\r\u2028\u2029\uFEFF"

    private val EMAIL = Regex("^[^\\s@]{1,64}@[^\\s@.]+(\\.[^\\s@.]+)+$")

    /** "invalid_username" / "reserved_username", or null when the name may be tried. */
    fun usernameProblem(username: String): String? = when {
        !USERNAME.matches(username) -> "invalid_username"
        username.replace("_", "").replace(".", "") in RESERVED -> "reserved_username"
        else -> null
    }

    /** The username [login] names, or null when it names an email: the service reads any login with an @ as an address. */
    fun loginUsername(login: String): String? = login.trim().lowercase().takeIf { '@' !in it }

    /**
     * True for 6+ characters that are not one repeated character, a straight run up or down
     * (123456, abcdef, 987654), a top common password, or the username.
     */
    fun passwordAcceptable(password: String, username: String?): Boolean {
        val codePoints = password.lowercase().toCodePoints()
        if (codePoints.size < PASSWORD_MIN || password.length > PASSWORD_MAX) return false
        val steps = codePoints.zipWithNext { previous, next -> next - previous }.toSet()
        val straight = steps.size == 1 && steps.first() in -1..1
        val lower = password.lowercase()
        return !straight && lower !in COMMON_PASSWORDS && lower != username
    }

    /**
     * The nickname as the service keeps it (`accounts/nickname.ts`): NFC, ’ as ', each run of space separators one
     * space, trimmed as JavaScript trims. The Rust app's `normalize_nickname` gives the same string.
     */
    fun normalizeNickname(nickname: String): String {
        val composed = nickname.nfc().replace('\u2019', '\'')
        val collapsed = StringBuilder(composed.length)
        var inSpaces = false
        for (character in composed) {
            val space = character.isSpaceSeparator()
            when {
                !space -> collapsed.append(character)
                !inSpaces -> collapsed.append(' ')
            }
            inSpaces = space
        }
        return collapsed.trim { it.isSpaceSeparator() || it in JS_OTHER_WHITESPACE }.toString()
    }

    /** In Unicode code points. The only nickname rule checked here; the service judges the rest. */
    fun nicknameLength(nickname: String): Int = normalizeNickname(nickname).codePointCount()

    fun nicknameLengthOk(nickname: String): Boolean = nicknameLength(nickname) in NICKNAME_MIN..NICKNAME_MAX

    /** The trimmed, lowercased address, or null when it is not one. */
    fun normalizeEmail(email: String): String? = email.trim().lowercase().takeIf { it.length <= 254 && EMAIL.matches(it) }

    /** General category Zs, all of which is in the BMP. */
    private fun Char.isSpaceSeparator(): Boolean = category == CharCategory.SPACE_SEPARATOR

    private fun String.toCodePoints(): List<Int> {
        val points = ArrayList<Int>(length)
        var index = 0
        while (index < length) {
            val high = this[index]
            if (high.isHighSurrogate() && index + 1 < length && this[index + 1].isLowSurrogate()) {
                points += (high.code - 0xD800) * 0x400 + (this[index + 1].code - 0xDC00) + 0x10000
                index += 2
            } else {
                points += high.code
                index++
            }
        }
        return points
    }
}

internal expect fun String.nfc(): String
