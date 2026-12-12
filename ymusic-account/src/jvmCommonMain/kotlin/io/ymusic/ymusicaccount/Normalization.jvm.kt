package io.ymusic.ymusicaccount

import java.text.Normalizer

internal actual fun String.nfkc(): String = Normalizer.normalize(this, Normalizer.Form.NFKC)

internal actual fun String.nfc(): String = Normalizer.normalize(this, Normalizer.Form.NFC)
