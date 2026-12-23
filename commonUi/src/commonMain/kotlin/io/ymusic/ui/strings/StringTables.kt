package io.ymusic.ui.strings

import androidx.compose.ui.text.intl.Locale
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.STRING_ENTRY_COUNT
import io.ymusic.ui.resources.STRING_ENTRY_END
import io.ymusic.ui.resources.STRING_ENTRY_MISSING
import io.ymusic.ui.resources.stringTableFile
import kotlinx.atomicfu.locks.SynchronizedObject
import kotlinx.atomicfu.locks.synchronized
import kotlin.concurrent.Volatile
import kotlin.coroutines.Continuation
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.coroutines.startCoroutine

/**
 * The generated string tables: the last requested locale's and, once a key without a translation is read, the base's.
 */
internal object StringTables {
    private class Translations(val language: String, val region: String, val tables: List<Array<String?>>) {
        fun isFor(locale: Locale): Boolean = language == locale.language && region == locale.region

        fun entry(index: Int): String? = tables.firstNotNullOfOrNull { it[index] }
    }

    private val lock = SynchronizedObject()

    @Volatile
    private var translations: Translations? = null

    @Volatile
    private var base: Array<String?>? = null

    /** The entry at [index] for language + region, else language, else the base. Reads the tables on first use. */
    fun entry(index: Int, locale: Locale): String = loadedEntry(index, locale) ?: synchronized(lock) {
        val current = translations?.takeIf { it.isFor(locale) } ?: readTranslations(locale).also { translations = it }
        current.entry(index) ?: checkNotNull((base ?: readTable("base").also { base = it })[index])
    }

    /** [entry], or null when that has a table to read first. */
    fun loadedEntry(index: Int, locale: Locale): String? {
        val current = translations?.takeIf { it.isFor(locale) } ?: return null
        return current.entry(index) ?: base?.get(index)
    }

    private fun readTranslations(locale: Locale): Translations {
        val files = listOfNotNull(stringTableFile("${locale.language}-${locale.region}"), stringTableFile(locale.language))
        return Translations(locale.language, locale.region, files.map(::readTable))
    }

    private fun readTable(name: String): Array<String?> {
        val text = readResource("files/strings/$name").decodeToString(throwOnInvalidSequence = true)
        val entries = arrayOfNulls<String>(STRING_ENTRY_COUNT)
        var start = 0
        for (index in entries.indices) {
            val end = text.indexOf(STRING_ENTRY_END, start)
            check(end >= 0) { "String table $name ends at entry $index of $STRING_ENTRY_COUNT" }
            if (text[start] != STRING_ENTRY_MISSING) entries[index] = text.substring(start, end)
            start = end + 1
        }
        check(start == text.length) { "String table $name has more than $STRING_ENTRY_COUNT entries" }
        return entries
    }

    /** [Res.readBytes] is suspend only for the web; elsewhere it returns without suspending. */
    private fun readResource(path: String): ByteArray {
        var result: Result<ByteArray>? = null
        suspend { Res.readBytes(path) }.startCoroutine(Continuation(EmptyCoroutineContext) { result = it })
        return checkNotNull(result) { "Reading $path suspended" }.getOrThrow()
    }
}
