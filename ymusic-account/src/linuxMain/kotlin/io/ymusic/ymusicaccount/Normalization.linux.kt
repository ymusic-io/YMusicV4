package io.ymusic.ymusicaccount

/** No normalizer here, and no app ships on this target. */
internal actual fun String.nfkc(): String {
    require(all { it.code < 0x80 }) { "no NFKC on linux native" }
    return this
}

/** Unchanged: no normalizer here, and a nickname must not throw. */
internal actual fun String.nfc(): String = this
