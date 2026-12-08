package io.ymusic.ymix

/**
 * Values kept in [comparator] order, each under its own key, with the index of a key at hand. A [put] moves a value
 * from where it was toward its new place one step at a time, so a change of a few places costs a few moves, not a
 * sort. [comparator] must be a total order over the held values (no two compare equal), and a value must not change
 * its order while held other than through [put].
 */
class SortedIndexMap<K, V>(private val comparator: Comparator<in V>) {
    private val items = ArrayList<V>()
    private val keys = ArrayList<K>()
    private val indices = HashMap<K, Int>()

    val size: Int get() = items.size

    /** In order; a live view, valid until the next write. */
    val values: List<V> get() = items

    fun indexOf(key: K): Int = indices[key] ?: -1

    operator fun get(key: K): V? = indices[key]?.let { items[it] }

    operator fun contains(key: K): Boolean = key in indices

    fun valueAt(index: Int): V = items[index]

    fun last(): V = items.last()

    /** Puts [value] under [key] in its place; the value it replaced, if any. */
    fun put(key: K, value: V): V? {
        val held = indices[key]
        var index: Int
        val old: V?
        val order: Int
        if (held == null) {
            items.add(value)
            keys.add(key)
            index = items.size - 1
            old = null
            order = -1
        } else {
            index = held
            old = items[held]
            order = comparator.compare(value, old)
        }
        if (order > 0) {
            while (index + 1 < items.size && comparator.compare(value, items[index + 1]) > 0) {
                move(index + 1, index)
                index++
            }
        } else if (order < 0) {
            while (index > 0 && comparator.compare(value, items[index - 1]) < 0) {
                move(index - 1, index)
                index--
            }
        }
        items[index] = value
        keys[index] = key
        indices[key] = index
        return old
    }

    fun remove(key: K): V? {
        val index = indices.remove(key) ?: return null
        val old = items[index]
        for (from in index + 1 until items.size) move(from, from - 1)
        items.removeAt(items.lastIndex)
        keys.removeAt(keys.lastIndex)
        return old
    }

    /** Drops every value past the first [size]. */
    fun trim(size: Int) {
        while (items.size > size) {
            indices.remove(keys.removeAt(keys.lastIndex))
            items.removeAt(items.lastIndex)
        }
    }

    fun clear() {
        items.clear()
        keys.clear()
        indices.clear()
    }

    private fun move(from: Int, to: Int) {
        items[to] = items[from]
        val key = keys[from]
        keys[to] = key
        indices[key] = to
    }
}
