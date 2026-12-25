package dev.karyalabs.bloodpdf

import java.nio.ByteBuffer
import java.nio.ByteOrder

data class Rect(val x0: Float, val y0: Float, val x1: Float, val y1: Float)

/** How large to show the page a link leads to. */
sealed interface Fit {
    data object Keep : Fit
    data class Zoom(val scale: Float) : Fit
    data object Page : Fit
    data object Width : Fit
    data object Height : Fit
    data class Area(val area: Rect) : Fit
}

/** Where a link or an outline entry leads. */
sealed interface Target {
    data object Nothing : Target
    /** [x] and [y] are null when left open. */
    data class Page(val page: Int, val x: Float?, val y: Float?, val fit: Fit) : Target
    /** An address may have any scheme, so check it before opening it. */
    data class Uri(val uri: String) : Target
    data class File(val path: String, val page: Int?) : Target
}

data class Link(val areas: List<Rect>, val target: Target)

/** An item's children follow it, one deeper. */
data class OutlineItem(val title: String, val depth: Int, val open: Boolean, val bold: Boolean, val italic: Boolean, val color: Int, val target: Target)

data class Info(
    val title: String, val author: String, val subject: String, val keywords: String,
    val creator: String, val producer: String, val created: String, val modified: String,
)

data class Layer(val shown: Boolean, val name: String)

enum class FieldKind { Text, Check, Radio, Button, List, Combo, Signature }

/** A place on a page where a form field shows. [id] is 0 when it cannot be changed. */
data class Field(
    val id: Int, val kind: FieldKind, val name: String, val label: String, val value: String, val area: Rect,
    val options: List<String>, val picked: List<Int>, val on: Boolean, val readOnly: Boolean, val required: Boolean,
    val multiline: Boolean, val password: Boolean, val several: Boolean, val editable: Boolean, val limit: Int?,
)

/** Reads the records that render/records.blood writes. */
internal class Reader(buffer: ByteBuffer) {
    private val data = (buffer.duplicate().rewind() as ByteBuffer).order(ByteOrder.LITTLE_ENDIAN)

    fun rest() = ByteArray(data.remaining()).also { data.get(it) }

    fun string() = ByteArray(data.getInt()).also { data.get(it) }.let { String(it) }

    fun <T> list(item: Reader.() -> T): List<T> = List(data.getInt()) { item() }

    private fun rect() = Rect(data.getFloat(), data.getFloat(), data.getFloat(), data.getFloat())

    private fun target(): Target = when (data.get().toInt()) {
        1 -> {
            val (page, x, y) = Triple(data.getInt(), data.getFloat(), data.getFloat())
            val (kind, a, b) = Triple(data.get().toInt(), data.getFloat(), data.getFloat())
            val fit = when (kind) {
                1 -> Fit.Zoom(a)
                2 -> Fit.Page
                3 -> Fit.Width
                4 -> Fit.Height
                5 -> Fit.Area(Rect(x, y, a, b))
                else -> Fit.Keep
            }
            Target.Page(page, x.takeUnless { it.isNaN() }, y.takeUnless { it.isNaN() }, fit)
        }
        2 -> Target.Uri(string())
        3 -> Target.File(string(), data.getInt().takeIf { it != -1 })
        else -> Target.Nothing
    }

    fun layer() = Layer(data.get().toInt() == 1, string())

    fun link() = Link(list { rect() }, target())

    fun outlineItem(): OutlineItem {
        val (depth, flags, color) = Triple(data.getInt(), data.get().toInt(), data.getInt())
        return OutlineItem(string(), depth, flags and 1 != 0, flags and 2 != 0, flags and 4 != 0, color, target())
    }

    fun field(): Field {
        val (id, kind, flags) = Triple(data.getInt(), data.get().toInt(), data.get().toInt())
        val (area, limit) = rect() to data.getInt()
        val has = { bit: Int -> flags and bit != 0 }
        return Field(
            id, FieldKind.entries[kind], string(), string(), string(), area, list { string() }, list { data.getInt() },
            has(1), has(2), has(4), has(8), has(16), has(32), has(64), limit.takeIf { it != 0 },
        )
    }
}
