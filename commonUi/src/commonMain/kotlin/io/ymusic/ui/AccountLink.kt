package io.ymusic.ui

import io.ymusic.remoteconfig.ApiService
import io.ymusic.ymusicaccount.YmusicDevice
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import okio.ByteString.Companion.encodeUtf8
import okio.ByteString.Companion.toByteString

/**
 * A device asking to be signed in to the scanning phone's ymusic account: a relay slot and key as in
 * [DeviceLinkOffer], who the device is to the account service ([device]) and the [name] the phone shows
 * before it confirms.
 */
class AccountLinkOffer(
    val id: String,
    val key: ByteArray,
    val device: YmusicDevice,
    val name: String,
) {
    val qrPayload: String
        get() = "$ACCOUNT_QR_PREFIX$id|${KEY_FIELD}${key.toByteString().base64Url()}|${INSTALL_FIELD}${device.installId}" +
            "|${PLATFORM_FIELD}${device.platform}|${NAME_FIELD}${name.encodeUtf8().base64Url()}"
}

/** What a scanned QR asks this phone for. */
internal sealed interface ScannedLink {
    /** The phone's YouTube sign-in, sent to the slot. */
    class YouTube(val id: String, val key: ByteArray) : ScannedLink

    /** A session of the phone's ymusic account for the device that shows the QR. */
    class Account(val offer: AccountLinkOffer) : ScannedLink
}

internal fun parseLinkQr(raw: String): ScannedLink? =
    parseDeviceLinkQr(raw)?.let { (id, key) -> ScannedLink.YouTube(id, key) } ?: parseAccountLinkQr(raw)?.let(ScannedLink::Account)

internal fun parseAccountLinkQr(raw: String): AccountLinkOffer? {
    val text = raw.trim()
    if (!text.startsWith(ACCOUNT_QR_PREFIX)) return null
    val parts = text.removePrefix(ACCOUNT_QR_PREFIX).split('|')
    val id = parts.first().takeIf { LINK_ID.matches(it) } ?: return null
    val fields = parts.drop(1)
    fun field(tag: String): String? = fields.firstOrNull { it.startsWith(tag) }?.substring(tag.length)
    val key = field(KEY_FIELD)?.decodeBase64Url()?.takeIf { it.size == KEY_LEN } ?: return null
    val installId = field(INSTALL_FIELD)?.takeIf { INSTALL_ID.matches(it) } ?: return null
    val platform = field(PLATFORM_FIELD)?.takeIf { PLATFORM.matches(it) } ?: return null
    val name = field(NAME_FIELD)?.decodeBase64Url()?.decodeToString()?.let(::accountLinkName)?.ifEmpty { null } ?: return null
    return AccountLinkOffer(id, key, YmusicDevice(installId, platform), name)
}

/**
 * [raw] as the account service takes a device name (`accounts` `invalid_name`): one line, no control characters or
 * line separators, trimmed, [NAME_MAX] code points at most.
 */
internal fun accountLinkName(raw: String): String {
    val line = CharArray(raw.length) { index -> raw[index].takeUnless { it.category in NAME_BREAKS } ?: ' ' }.concatToString().trim()
    var end = 0
    var codePoints = 0
    while (end < line.length && codePoints < NAME_MAX) {
        end += if (line[end].isHighSurrogate() && end + 1 < line.length && line[end + 1].isLowSurrogate()) 2 else 1
        codePoints++
    }
    return line.substring(0, end).trimEnd()
}

/** Opens a relay slot for [device]; [name] is what the shell calls this device, the platform's name standing in for none. */
suspend fun createAccountLinkOffer(api: ApiService?, device: YmusicDevice, name: String?): AccountLinkOffer =
    AccountLinkOffer(openDeviceLinkSlot(api), deviceLinkKey(), device, accountLinkName(name.orEmpty()).ifEmpty { device.platform })

internal suspend fun postAccountLinkToken(api: ApiService?, offer: AccountLinkOffer, token: String) {
    val payload = buildJsonObject { put(TOKEN_KEY, JsonPrimitive(token)) }.toString()
    putDeviceLinkPayload(api, offer.id, offer.key, payload.encodeToByteArray())
}

/** Waits for the phone's answer in [offer]'s slot: the session token this device signs in with. */
suspend fun awaitAccountLinkToken(api: ApiService?, offer: AccountLinkOffer): String =
    awaitDeviceLink { takeDeviceLinkPayload(api, offer.id, offer.key)?.let(::decodeToken) }

private fun decodeToken(plain: ByteArray): String {
    val json = try {
        Json.parseToJsonElement(plain.decodeToString())
    } catch (error: SerializationException) {
        throw IllegalStateException("bad-payload", error)
    }
    val token = ((json as? JsonObject)?.get(TOKEN_KEY) as? JsonPrimitive)?.takeIf { it.isString }?.content
    return token?.ifEmpty { null } ?: error("bad-payload")
}

private const val ACCOUNT_QR_PREFIX = "ymusic-account:1:"
private const val KEY_FIELD = "k="
private const val INSTALL_FIELD = "i="
private const val PLATFORM_FIELD = "p="
private const val NAME_FIELD = "n="
private const val TOKEN_KEY = "token"
private val INSTALL_ID = Regex("^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$")
private val PLATFORM = Regex("^[a-z0-9_-]{1,32}$")
private const val NAME_MAX = 40
private val NAME_BREAKS = setOf(CharCategory.CONTROL, CharCategory.LINE_SEPARATOR, CharCategory.PARAGRAPH_SEPARATOR)
