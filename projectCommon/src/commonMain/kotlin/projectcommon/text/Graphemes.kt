package projectcommon.text

import projectcommon.text.GraphemeCategory.CR
import projectcommon.text.GraphemeCategory.Control
import projectcommon.text.GraphemeCategory.Extend
import projectcommon.text.GraphemeCategory.ExtendedPictographic
import projectcommon.text.GraphemeCategory.IncbConsonant
import projectcommon.text.GraphemeCategory.L
import projectcommon.text.GraphemeCategory.LF
import projectcommon.text.GraphemeCategory.LV
import projectcommon.text.GraphemeCategory.LVT
import projectcommon.text.GraphemeCategory.Prepend
import projectcommon.text.GraphemeCategory.RegionalIndicator
import projectcommon.text.GraphemeCategory.SpacingMark
import projectcommon.text.GraphemeCategory.T
import projectcommon.text.GraphemeCategory.V
import projectcommon.text.GraphemeCategory.ZWJ

/**
 * Text as a reader counts it: extended grapheme clusters (UAX #29), so an emoji sequence, a flag, a Hangul syllable
 * or a letter with its marks is one. Pure Kotlin, so every platform counts alike, and as the Rust app's
 * unicode-segmentation does.
 */
object Graphemes {
    fun split(text: String): List<String> {
        val clusters = ArrayList<String>()
        var start = 0
        while (start < text.length) {
            val end = clusterEnd(text, start)
            clusters += text.substring(start, end)
            start = end
        }
        return clusters
    }

    fun count(text: String): Int {
        var count = 0
        var start = 0
        while (start < text.length) {
            start = clusterEnd(text, start)
            count++
        }
        return count
    }

    fun first(text: String): String? = if (text.isEmpty()) null else text.substring(0, clusterEnd(text, 0))

    private fun clusterEnd(text: String, start: Int): Int {
        val cluster = ClusterScan()
        var index = start
        while (index < text.length) {
            val codePoint = codePointAt(text, index)
            val category = GraphemeTable.categoryOf(codePoint)
            if (index > start && cluster.breaksBefore(category)) return index
            cluster.append(codePoint, category)
            index += if (codePoint >= 0x10000) 2 else 1
        }
        return index
    }

    private fun codePointAt(text: String, index: Int): Int {
        val high = text[index]
        if (high.isHighSurrogate() && index + 1 < text.length && text[index + 1].isLowSurrogate()) {
            return (high.code - 0xD800) * 0x400 + (text[index + 1].code - 0xDC00) + 0x10000
        }
        return high.code
    }

    private class ClusterScan {
        private var previous = GraphemeCategory.Other
        private var regionalIndicators = 0
        private var pictographicRun = false
        private var joinerAfterPictographic = false
        private var conjunctConsonant = false
        private var conjunctLinked = false

        fun breaksBefore(next: GraphemeCategory): Boolean = when {
            previous == CR && next == LF -> false // GB3
            previous == CR || previous == LF || previous == Control -> true // GB4
            next == CR || next == LF || next == Control -> true // GB5
            previous == L && (next == L || next == V || next == LV || next == LVT) -> false // GB6
            (previous == LV || previous == V) && (next == V || next == T) -> false // GB7
            (previous == LVT || previous == T) && next == T -> false // GB8
            next == Extend || next == ZWJ || next == SpacingMark -> false // GB9, GB9a
            previous == Prepend -> false // GB9b
            next == IncbConsonant -> !conjunctLinked // GB9c
            previous == ZWJ && next == ExtendedPictographic -> !joinerAfterPictographic // GB11
            previous == RegionalIndicator && next == RegionalIndicator -> regionalIndicators % 2 == 0 // GB12, GB13
            else -> true // GB999
        }

        fun append(codePoint: Int, category: GraphemeCategory) {
            regionalIndicators = if (category == RegionalIndicator) regionalIndicators + 1 else 0
            joinerAfterPictographic = category == ZWJ && pictographicRun
            pictographicRun = category == ExtendedPictographic || (category == Extend && pictographicRun)
            when {
                category == IncbConsonant -> {
                    conjunctConsonant = true
                    conjunctLinked = false
                }
                GraphemeTable.isIncbLinker(codePoint) -> conjunctLinked = conjunctConsonant
                GraphemeTable.isIncbExtend(codePoint, category) -> Unit
                else -> {
                    conjunctConsonant = false
                    conjunctLinked = false
                }
            }
            previous = category
        }
    }
}
