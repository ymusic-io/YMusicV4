import org.gradle.api.DefaultTask
import org.gradle.api.GradleException
import org.gradle.api.file.ConfigurableFileCollection
import org.gradle.api.file.DirectoryProperty
import org.gradle.api.provider.Property
import org.gradle.api.tasks.CacheableTask
import org.gradle.api.tasks.Input
import org.gradle.api.tasks.InputFiles
import org.gradle.api.tasks.OutputDirectory
import org.gradle.api.tasks.PathSensitive
import org.gradle.api.tasks.PathSensitivity
import org.gradle.api.tasks.TaskAction
import org.w3c.dom.Element
import org.w3c.dom.Node
import org.w3c.dom.NodeList
import org.xml.sax.SAXException
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

private const val ENTRY_END = '\u0000'
private const val MISSING = '\u0001'
private const val ITEM_SEPARATOR = '\u0002'

/** An item of a plural starts with its quantity's index here; `PluralCategory` in :commonUi has the same order. */
private val QUANTITIES = listOf("zero", "one", "two", "few", "many", "other")

private val LOCALE_FOLDER = Regex("values-([a-z]{2,3})(?:-r([A-Z]{2}))?")
private val KEY = Regex("[A-Za-z_][A-Za-z0-9_]*")

private enum class ValueType(val tag: String, val accessor: String, val resourceClass: String) {
    STRING("string", "string", "StringResource"),
    PLURAL("plurals", "plurals", "PluralStringResource"),
    ARRAY("string-array", "array", "StringArrayResource"),
}

private data class ValueKey(val type: ValueType, val name: String)

/**
 * Turns the `values*` folders into one table per locale and the `Res.string` / `Res.plurals` / `Res.array`
 * accessors that index it.
 *
 * A table is UTF-8 text holding one entry per key of the base `values/strings.xml`, in that file's order; a key's
 * position is the number its accessor returns. Locales with the same content (`iw` and `he`) share a file.
 */
@CacheableTask
abstract class GenerateStringTables : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val valuesFiles: ConfigurableFileCollection

    @get:Input
    abstract val resPackage: Property<String>

    /** The package holding `StringResource` and its siblings. */
    @get:Input
    abstract val runtimePackage: Property<String>

    @get:OutputDirectory
    abstract val tablesDir: DirectoryProperty

    @get:OutputDirectory
    abstract val kotlinDir: DirectoryProperty

    @TaskAction
    fun generate() {
        val files = valuesFiles.files.sortedBy { it.parentFile.name }
        files.firstOrNull { it.name != "strings.xml" }?.let { fail(it, "only strings.xml is supported in a values folder") }
        val baseFile = files.firstOrNull { it.parentFile.name == "values" } ?: throw GradleException("values/strings.xml is missing")
        val base = parseValues(baseFile)
        val keys = base.keys.toList()

        val tables = tablesDir.get().asFile.apply {
            deleteRecursively()
            mkdirs()
        }
        tables.resolve("base").writeText(encodeTable(keys, base))
        val fileByContent = mutableMapOf<String, String>()
        val fileByLocale = files.filter { it != baseFile }.associate { file ->
            val folder = LOCALE_FOLDER.matchEntire(file.parentFile.name) ?: fail(file, "the folder is not values-<language>[-r<REGION>]")
            val locale = folder.groupValues.drop(1).filter { it.isNotEmpty() }.joinToString("-")
            val values = parseValues(file)
            (values.keys - base.keys).firstOrNull()?.let { fail(file, "<${it.type.tag} name=\"${it.name}\"> is not in values/strings.xml") }
            val content = encodeTable(keys, values)
            locale to fileByContent.getOrPut(content) { locale.also { tables.resolve(it).writeText(content) } }
        }
        writeKotlin(keys, fileByLocale)
    }

    private fun writeKotlin(keys: List<ValueKey>, fileByLocale: Map<String, String>) {
        val sources = kotlinDir.get().asFile.apply {
            deleteRecursively()
            mkdirs()
        }
        ValueType.values().forEach { type ->
            sources.resolve("${type.resourceClass}s.kt").writeText(
                buildString {
                    appendLine("package ${resPackage.get()}\n")
                    appendLine("import ${runtimePackage.get()}.${type.resourceClass}\n")
                    keys.forEachIndexed { index, key ->
                        if (key.type == type) appendLine("val Res.${type.accessor}.`${key.name}`: ${type.resourceClass} get() = ${type.resourceClass}($index)")
                    }
                },
            )
        }
        sources.resolve("StringTableFiles.kt").writeText(
            buildString {
                appendLine("package ${resPackage.get()}\n")
                appendLine("internal const val STRING_ENTRY_COUNT = ${keys.size}")
                appendLine("internal const val STRING_ENTRY_END = ${ENTRY_END.literal()}")
                appendLine("internal const val STRING_ENTRY_MISSING = ${MISSING.literal()}")
                appendLine("internal const val STRING_ITEM_SEPARATOR = ${ITEM_SEPARATOR.literal()}\n")
                appendLine("/** The table of a locale (`pt`, `zh-TW`), null for one without translations. */")
                appendLine("internal fun stringTableFile(locale: String): String? = when (locale) {")
                fileByLocale.entries.groupBy({ it.value }, { it.key }).forEach { (file, locales) ->
                    appendLine("    ${locales.joinToString { "\"$it\"" }} -> \"$file\"")
                }
                appendLine("    else -> null")
                appendLine("}")
            },
        )
    }

    private fun parseValues(file: File): Map<ValueKey, String> {
        val document = try {
            DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
        } catch (error: SAXException) {
            throw GradleException("$file: ${error.message}", error)
        }
        if (document.documentElement.tagName != "resources") fail(file, "the root element is not <resources>")
        val values = LinkedHashMap<ValueKey, String>()
        document.documentElement.childNodes.elements().forEach { element ->
            val type = ValueType.values().firstOrNull { it.tag == element.tagName } ?: fail(file, "unknown element <${element.tagName}>")
            val name = element.getAttribute("name")
            if (!KEY.matches(name)) fail(file, "<${type.tag} name=\"$name\"> is not a valid key")
            val value = when (type) {
                ValueType.STRING -> element.value(file)
                ValueType.ARRAY -> element.items(file).joinToString("$ITEM_SEPARATOR") { it.value(file) }
                ValueType.PLURAL -> encodePlural(file, name, element)
            }
            if (values.put(ValueKey(type, name), value) != null) fail(file, "<${type.tag} name=\"$name\"> is declared twice")
        }
        return values
    }

    private fun encodePlural(file: File, name: String, element: Element): String {
        val items = element.items(file).map { item ->
            val quantity = QUANTITIES.indexOf(item.getAttribute("quantity"))
            if (quantity < 0) fail(file, "$name: unknown quantity \"${item.getAttribute("quantity")}\"")
            quantity to item.value(file)
        }
        if (items.distinctBy { it.first }.size != items.size) fail(file, "$name: a quantity is declared twice")
        if (items.none { it.first == QUANTITIES.indexOf("other") }) fail(file, "$name: the quantity \"other\" is missing")
        return items.joinToString("$ITEM_SEPARATOR") { (quantity, text) -> "$quantity$text" }
    }

    private fun Element.items(file: File): List<Element> {
        val items = childNodes.elements()
        if (items.isEmpty() || items.any { it.tagName != "item" }) fail(file, "${getAttribute("name")}: expected one or more <item>")
        return items
    }

    private fun Element.value(file: File): String {
        val text = unescape(textContent)
        if (text.any { it < ' ' && it != '\n' && it != '\t' && it != '\r' }) fail(file, "\"$text\" contains a control character")
        return text
    }

    private fun encodeTable(keys: List<ValueKey>, values: Map<ValueKey, String>): String = buildString {
        keys.forEach { key -> append(values[key] ?: MISSING).append(ENTRY_END) }
    }

    private fun fail(file: File, reason: String): Nothing =
        throw GradleException("${file.parentFile.name}/${file.name}: $reason")
}

private fun NodeList.elements(): List<Element> =
    (0 until length).map { item(it) }.filter { it.nodeType == Node.ELEMENT_NODE }.map { it as Element }

private fun Char.literal(): String = "'\\u%04x'".format(code)

private val ESCAPE = Regex("""\\(?:\\|n|t|u([0-9a-fA-F]{4}))""")

/** The escapes Compose resources knows; any other backslash stays as written. */
private fun unescape(raw: String): String = ESCAPE.replace(raw) { match ->
    when (match.value) {
        "\\\\" -> "\\"
        "\\n" -> "\n"
        "\\t" -> "\t"
        else -> match.groupValues[1].toInt(16).toChar().toString()
    }
}
