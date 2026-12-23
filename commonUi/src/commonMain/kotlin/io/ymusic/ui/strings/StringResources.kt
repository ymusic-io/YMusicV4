package io.ymusic.ui.strings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.remember
import androidx.compose.ui.text.intl.Locale
import io.ymusic.ui.resources.STRING_ITEM_SEPARATOR
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import kotlin.jvm.JvmInline

/** A `<string>`, as its position in the string tables. */
@JvmInline
value class StringResource internal constructor(internal val index: Int)

/** A `<plurals>`, as its position in the string tables. */
@JvmInline
value class PluralStringResource internal constructor(internal val index: Int)

/** A `<string-array>`, as its position in the string tables. */
@JvmInline
value class StringArrayResource internal constructor(internal val index: Int)

@Composable
@ReadOnlyComposable
fun stringResource(resource: StringResource): String = StringTables.entry(resource.index, currentLocale)

/** [formatArgs] replace the `%1$s` / `%1$d` placeholders by position. */
@Composable
fun stringResource(resource: StringResource, vararg formatArgs: Any): String =
    rememberFormatted(stringResource(resource), formatArgs)

@Composable
@ReadOnlyComposable
fun pluralStringResource(resource: PluralStringResource, quantity: Int): String {
    val locale = currentLocale
    return pluralForm(StringTables.entry(resource.index, locale), locale, quantity)
}

@Composable
fun pluralStringResource(resource: PluralStringResource, quantity: Int, vararg formatArgs: Any): String =
    rememberFormatted(pluralStringResource(resource, quantity), formatArgs)

@Composable
fun stringArrayResource(resource: StringArrayResource): List<String> {
    val entry = StringTables.entry(resource.index, currentLocale)
    return remember(entry) { entry.split(STRING_ITEM_SEPARATOR) }
}

suspend fun getString(resource: StringResource): String = loadEntry(resource.index, currentLocale)

suspend fun getString(resource: StringResource, vararg formatArgs: Any): String =
    getString(resource).withArgs(formatArgs.map { it.toString() })

suspend fun getPluralString(resource: PluralStringResource, quantity: Int): String {
    val locale = currentLocale
    return pluralForm(loadEntry(resource.index, locale), locale, quantity)
}

suspend fun getPluralString(resource: PluralStringResource, quantity: Int, vararg formatArgs: Any): String =
    getPluralString(resource, quantity).withArgs(formatArgs.map { it.toString() })

private suspend fun loadEntry(index: Int, locale: Locale): String =
    StringTables.loadedEntry(index, locale) ?: withContext(Dispatchers.IO) { StringTables.entry(index, locale) }

@Composable
private fun rememberFormatted(text: String, formatArgs: Array<out Any>): String {
    val args = formatArgs.map { it.toString() }
    return remember(text, args) { text.withArgs(args) }
}

// Not snapshot state: `applyUiLocale`'s caller rebuilds the composition.
@Suppress("DEPRECATION")
private val currentLocale: Locale get() = Locale.current

private val Placeholder = Regex("""%(\d+)\$[ds]""")

private fun String.withArgs(args: List<String>): String =
    Placeholder.replace(this) { match -> args[match.groupValues[1].toInt() - 1] }

private fun pluralForm(entry: String, locale: Locale, quantity: Int): String {
    val forms = entry.split(STRING_ITEM_SEPARATOR)
    fun form(category: PluralCategory): String? = forms.firstOrNull { it[0] == '0' + category.ordinal }?.substring(1)
    return form(pluralCategory(locale.language, locale.region, quantity)) ?: checkNotNull(form(PluralCategory.OTHER))
}
