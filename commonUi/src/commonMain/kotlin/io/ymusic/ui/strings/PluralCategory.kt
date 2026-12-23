package io.ymusic.ui.strings

import io.ymusic.ui.resources.stringTableFile
import kotlin.math.absoluteValue

/** In the order of `QUANTITIES` in buildSrc's StringTables.kt. */
internal enum class PluralCategory { ZERO, ONE, TWO, FEW, MANY, OTHER }

/**
 * The CLDR plural rules for whole numbers, for the languages with a `values-*` folder. Any other language shows the
 * base strings, so it takes English's.
 */
internal fun pluralCategory(language: String, region: String, quantity: Int): PluralCategory {
    val number = quantity.absoluteValue
    val lastDigit = number % 10
    val lastTwo = number % 100
    val isMillions = number != 0 && number % 1_000_000 == 0
    return when (language) {
        "id", "in", "ja", "ko", "ms", "th", "vi", "zh" -> PluralCategory.OTHER
        "bn", "fa", "gu", "hi", "hy", "kn", "si" -> if (number <= 1) PluralCategory.ONE else PluralCategory.OTHER
        "en", "af", "az", "bg", "de", "el", "et", "eu", "hu", "ml", "mr", "ne", "nl", "so", "sw", "ta", "tr" -> oneOrOther(number)
        "fr", "pt" -> when {
            number == 1 || number == 0 && region != "PT" -> PluralCategory.ONE
            isMillions -> PluralCategory.MANY
            else -> PluralCategory.OTHER
        }
        "ca", "es", "it" -> if (isMillions) PluralCategory.MANY else oneOrOther(number)
        "he", "iw" -> if (number == 2) PluralCategory.TWO else oneOrOther(number)
        "mk" -> if (lastDigit == 1 && lastTwo != 11) PluralCategory.ONE else PluralCategory.OTHER
        "fil" -> if (number in 1..3 || lastDigit != 4 && lastDigit != 6 && lastDigit != 9) PluralCategory.ONE else PluralCategory.OTHER
        "ro" -> when {
            number == 1 -> PluralCategory.ONE
            number == 0 || lastTwo in 1..19 -> PluralCategory.FEW
            else -> PluralCategory.OTHER
        }
        "cs", "sk" -> if (number in 2..4) PluralCategory.FEW else oneOrOther(number)
        "hr", "sr", "ru", "uk", "pl" -> when {
            if (language == "pl") number == 1 else lastDigit == 1 && lastTwo != 11 -> PluralCategory.ONE
            lastDigit in 2..4 && lastTwo !in 12..14 -> PluralCategory.FEW
            language == "hr" || language == "sr" -> PluralCategory.OTHER
            else -> PluralCategory.MANY
        }
        "ar" -> when {
            number == 0 -> PluralCategory.ZERO
            number == 1 -> PluralCategory.ONE
            number == 2 -> PluralCategory.TWO
            lastTwo in 3..10 -> PluralCategory.FEW
            lastTwo >= 11 -> PluralCategory.MANY
            else -> PluralCategory.OTHER
        }
        else -> {
            check(stringTableFile(language) == null) { "$language has translations but no plural rule" }
            oneOrOther(number)
        }
    }
}

private fun oneOrOther(number: Int): PluralCategory = if (number == 1) PluralCategory.ONE else PluralCategory.OTHER
