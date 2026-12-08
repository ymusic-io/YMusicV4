package projectcommon.text

/**
 * Text as a reader counts it: extended grapheme clusters (UAX #29), so an emoji sequence, a flag or a letter with its
 * marks is one. Pure Kotlin, so every platform counts alike. Close enough for counting and initials, not for editing:
 * combining marks outside the BMP and prepended characters are not joined.
 */
object Graphemes {
    fun split(text: String): List<String> {
        val clusters = ArrayList<String>()
        var start = 0
        var index = 0
        var afterJoiner = false
        var regionalRun = 0
        while (index < text.length) {
            val codePoint = codePointAt(text, index)
            val regional = codePoint in REGIONAL_INDICATORS
            val joined = isExtend(codePoint) || (afterJoiner && isPictographic(codePoint)) || (regional && regionalRun % 2 == 1)
            if (index > start && !joined) {
                clusters += text.substring(start, index)
                start = index
                regionalRun = 0
            }
            afterJoiner = codePoint == ZERO_WIDTH_JOINER
            regionalRun = if (regional) regionalRun + 1 else 0
            index += if (codePoint >= 0x10000) 2 else 1
        }
        if (start < text.length) clusters += text.substring(start)
        return clusters
    }

    fun count(text: String): Int = split(text).size

    fun first(text: String): String? = split(text).firstOrNull()

    private const val ZERO_WIDTH_JOINER = 0x200D
    private val REGIONAL_INDICATORS = 0x1F1E6..0x1F1FF

    private fun codePointAt(text: String, index: Int): Int {
        val high = text[index]
        if (high.isHighSurrogate() && index + 1 < text.length && text[index + 1].isLowSurrogate()) {
            return (high.code - 0xD800) * 0x400 + (text[index + 1].code - 0xDC00) + 0x10000
        }
        return high.code
    }

    private fun isExtend(codePoint: Int): Boolean = when (codePoint) {
        0x200C, ZERO_WIDTH_JOINER -> true
        in 0xFE00..0xFE0F, in 0xE0100..0xE01EF -> true
        in 0x1F3FB..0x1F3FF -> true
        in 0xE0020..0xE007F -> true
        in 0x1160..0x11FF, in 0xD7B0..0xD7FF -> true
        else -> codePoint < 0x10000 && codePoint.toChar().category in MARKS
    }

    private val MARKS = setOf(CharCategory.NON_SPACING_MARK, CharCategory.ENCLOSING_MARK, CharCategory.COMBINING_SPACING_MARK)

    private fun isPictographic(codePoint: Int): Boolean = when (codePoint) {
        0x00A9, 0x00AE, 0x203C, 0x2049, 0x2122, 0x2139, 0x3030, 0x303D, 0x3297, 0x3299 -> true
        in 0x2194..0x21AA, in 0x2300..0x23FF, in 0x25AA..0x27BF, in 0x2934..0x2935, in 0x2B05..0x2B55 -> true
        in 0x1F000..0x1FAFF -> true
        else -> false
    }
}
