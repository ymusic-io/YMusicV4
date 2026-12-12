package io.ymusic.ymusicaccount

import okio.Buffer
import okio.ByteString
import okio.ByteString.Companion.encodeUtf8
import okio.ByteString.Companion.toByteString

/**
 * What the service gets instead of the password, which never leaves the device: the lowercase hex of
 * PBKDF2-HMAC-SHA256 over the password's NFKC form. The Rust app and the service's web deletion page
 * compute the same value, and the service stores a hash of it: changing anything here locks every account out.
 */
internal object PasswordHash {
    /** One for all accounts: a log-in names its account by username or by email, so neither can salt it. */
    private const val SALT = "ymusic-account-v1"
    private const val ITERATIONS = 200_000

    /** Slow on purpose: hundreds of milliseconds of CPU. */
    fun of(password: String): String = pbkdf2HmacSha256(password.nfkc().encodeUtf8(), SALT.encodeUtf8(), ITERATIONS).hex()
}

/** The text's NFKC form, so that a letter typed as one character or as a base and its accent is the same password. */
internal expect fun String.nfkc(): String

/**
 * PBKDF2's first output block (32 bytes). Android's own is missing below API 26, and a platform HMAC
 * call per iteration costs more than this does.
 */
internal fun pbkdf2HmacSha256(password: ByteString, salt: ByteString, iterations: Int): ByteString {
    val key = (if (password.size > BLOCK_BYTES) password.sha256() else password).toByteArray().copyOf(BLOCK_BYTES)
    val inner = IntArray(STATE_WORDS)
    val outer = IntArray(STATE_WORDS)
    val words = IntArray(SCHEDULE_WORDS)
    INITIAL_STATE.copyInto(inner)
    loadBlock(words, ByteArray(BLOCK_BYTES) { (key[it].toInt() xor 0x36).toByte() })
    compress(inner, words)
    INITIAL_STATE.copyInto(outer)
    loadBlock(words, ByteArray(BLOCK_BYTES) { (key[it].toInt() xor 0x5c).toByte() })
    compress(outer, words)

    // The salt and its block number have to fit one padded block.
    val first = Buffer().write(salt).writeInt(1).readByteArray()
    require(first.size <= BLOCK_BYTES - PADDING_BYTES) { "salt too long" }
    loadBlock(words, first.copyOf(BLOCK_BYTES).also { it[first.size] = 0x80.toByte() })
    words[15] = (BLOCK_BYTES + first.size) * 8

    val state = IntArray(STATE_WORDS)
    val result = IntArray(STATE_WORDS)
    repeat(iterations) { iteration ->
        if (iteration > 0) loadDigest(words, state)
        inner.copyInto(state)
        compress(state, words)
        loadDigest(words, state)
        outer.copyInto(state)
        compress(state, words)
        for (index in 0 until STATE_WORDS) result[index] = result[index] xor state[index]
    }
    return Buffer().apply { result.forEach { writeInt(it) } }.readByteArray().toByteString()
}

private const val BLOCK_BYTES = 64
private const val STATE_WORDS = 8
private const val SCHEDULE_WORDS = 64

/** SHA-256's end-of-message bit and length. */
private const val PADDING_BYTES = 9

private fun loadBlock(words: IntArray, block: ByteArray) {
    val buffer = Buffer().write(block)
    for (index in 0 until 16) words[index] = buffer.readInt()
}

/** The padded block of an HMAC's second half: a 32-byte digest after the 64-byte key block. */
private fun loadDigest(words: IntArray, digest: IntArray) {
    digest.copyInto(words)
    words[8] = 1 shl 31
    for (index in 9 until 15) words[index] = 0
    words[15] = (BLOCK_BYTES + 32) * 8
}

/** SHA-256's compression of the block in [words]' first 16 into [state]. */
private fun compress(state: IntArray, words: IntArray) {
    for (index in 16 until SCHEDULE_WORDS) {
        val early = words[index - 15]
        val late = words[index - 2]
        val sigma0 = early.rotateRight(7) xor early.rotateRight(18) xor (early ushr 3)
        val sigma1 = late.rotateRight(17) xor late.rotateRight(19) xor (late ushr 10)
        words[index] = words[index - 16] + sigma0 + words[index - 7] + sigma1
    }
    var a = state[0]
    var b = state[1]
    var c = state[2]
    var d = state[3]
    var e = state[4]
    var f = state[5]
    var g = state[6]
    var h = state[7]
    for (index in 0 until SCHEDULE_WORDS) {
        val sum1 = e.rotateRight(6) xor e.rotateRight(11) xor e.rotateRight(25)
        val choice = (e and f) xor (e.inv() and g)
        val temp1 = h + sum1 + choice + ROUND_CONSTANTS[index] + words[index]
        val sum0 = a.rotateRight(2) xor a.rotateRight(13) xor a.rotateRight(22)
        val majority = (a and b) xor (a and c) xor (b and c)
        h = g
        g = f
        f = e
        e = d + temp1
        d = c
        c = b
        b = a
        a = temp1 + sum0 + majority
    }
    state[0] += a
    state[1] += b
    state[2] += c
    state[3] += d
    state[4] += e
    state[5] += f
    state[6] += g
    state[7] += h
}

private val INITIAL_STATE = intArrayOf(
    0x6a09e667, 0xbb67ae85.toInt(), 0x3c6ef372, 0xa54ff53a.toInt(),
    0x510e527f, 0x9b05688c.toInt(), 0x1f83d9ab, 0x5be0cd19,
)

private val ROUND_CONSTANTS = intArrayOf(
    0x428a2f98, 0x71374491, 0xb5c0fbcf.toInt(), 0xe9b5dba5.toInt(),
    0x3956c25b, 0x59f111f1, 0x923f82a4.toInt(), 0xab1c5ed5.toInt(),
    0xd807aa98.toInt(), 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe.toInt(), 0x9bdc06a7.toInt(), 0xc19bf174.toInt(),
    0xe49b69c1.toInt(), 0xefbe4786.toInt(), 0x0fc19dc6, 0x240ca1cc,
    0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152.toInt(), 0xa831c66d.toInt(), 0xb00327c8.toInt(), 0xbf597fc7.toInt(),
    0xc6e00bf3.toInt(), 0xd5a79147.toInt(), 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e.toInt(), 0x92722c85.toInt(),
    0xa2bfe8a1.toInt(), 0xa81a664b.toInt(), 0xc24b8b70.toInt(), 0xc76c51a3.toInt(),
    0xd192e819.toInt(), 0xd6990624.toInt(), 0xf40e3585.toInt(), 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5,
    0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814.toInt(), 0x8cc70208.toInt(),
    0x90befffa.toInt(), 0xa4506ceb.toInt(), 0xbef9a3f7.toInt(), 0xc67178f2.toInt(),
)
