package dev.karyalabs.bloodpdf

import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** A call failed. [code] is the engine's number for the reason. */
open class PdfException(val code: Long) : Exception(
    when (code) {
        -1L -> "not a readable PDF"
        -2L -> "no such page"
        -4L -> "unsupported PDF feature, or a value the field does not take"
        -5L -> "past a safety limit"
        -7L -> "the document is closed"
        -9L -> "needs a password, or another one"
        Native.TRAPPED -> "internal engine error"
        else -> "error $code"
    },
)

class PasswordNeeded : PdfException(-9)

/** Premultiplied RGBA, `width * 4` bytes a row. On Android `Bitmap.copyPixelsFromBuffer(rgba)` takes it as it is (ARGB_8888). */
class Pixels(val width: Int, val height: Int, val rgba: ByteBuffer) {
    /** Puts the page on paper of another color, with [ink] for black, both 0xRRGGBB. */
    fun recolor(paper: Int, ink: Int) {
        val code = Native.recolor(rgba, width * height * 4L, paper, ink)
        if (code < 0) throw PdfException(code)
    }
}

enum class Format { Text, Markdown, Html }

/** What one character of a page reads as, and where it is. Spaces and line ends that the page only leaves room for have an empty box. */
data class Char(val text: String, val box: Rect)

data class PageText(val text: String, val chars: List<Char>)

/** Finds fonts that a file does not carry: gets the names of font files, best first, and answers the bytes of one or null. */
typealias Fonts = (List<String>) -> ByteArray?

/**
 * An open PDF, on Android and on any JVM. Pages count from 0; positions are in points from the top left corner of the page as shown.
 *
 * Any thread may use a document, one call at a time; open the file again to draw on several threads at once. Load the engine first:
 * `System.loadLibrary("bloodpdf")` on Android, or `System.load(path)`.
 */
class Document(bytes: ByteArray, password: String = "", private val fonts: Fonts = SystemFonts::find) : AutoCloseable {
    private val data = direct(bytes.size).put(bytes)
    private val dataLen = bytes.size.toLong()
    private var handle = 0L
    val pageCount: Int

    init {
        val secret = password.toByteArray()
        val out = direct(8)
        pageCount = check(Native.open(data, dataLen, direct(secret.size).put(secret), secret.size.toLong(), out)).toInt()
        handle = out.getLong(0)
    }

    @Synchronized
    override fun close() {
        if (handle != 0L) Native.close(handle)
        handle = 0
    }

    private fun supplyFont(): Long {
        val slot = check(Native.fontWanted(handle, data, dataLen))
        val names = direct(1024)
        val size = check(Native.fontFiles(slot, names, 1024))
        val font = fonts(String(names.bytes(size.toInt())).split("|")) ?: ByteArray(0)
        return Native.addFont(handle, data, dataLen, slot, direct(font.size).put(font), font.size.toLong())
    }

    /** Calls again for each font the page turns out to need. */
    private fun call(run: () -> Long): Long {
        if (handle == 0L) throw PdfException(-7)
        while (true) {
            val code = run()
            if (code != FONT_WANTED) return check(code)
            check(supplyFont())
        }
    }

    @Synchronized
    private fun kept(run: () -> Long): Reader {
        val size = call(run)
        val out = direct(size.toInt())
        call { Native.copy(handle, data, dataLen, out, size) }
        return Reader(out)
    }

    /** Width and height in points. */
    @Synchronized
    fun pageSize(page: Int): Pair<Double, Double> {
        val size = direct(16)
        call { Native.pageSize(handle, data, dataLen, page.toLong(), size, 2) }
        return size.getDouble(0) to size.getDouble(8)
    }

    fun pagePixels(page: Int, scale: Double = 1.0): Pair<Int, Int> {
        val (width, height) = pageSize(page)
        val pixels = { points: Double -> maxOf(1.0, Math.floor(points * scale + 0.999999)).toInt() }
        return pixels(width) to pixels(height)
    }

    /** Draws a page on white at [scale] pixels per point. */
    fun render(page: Int, scale: Double = 1.0): Pixels {
        val (width, height) = pagePixels(page, scale)
        return render(page, scale, 0, 0, width, height)
    }

    /** Draws only some pixels of a page. */
    @Synchronized
    fun render(page: Int, scale: Double, x: Int, y: Int, width: Int, height: Int): Pixels {
        val bytes = width.toLong() * height * 4
        if (x < 0 || y < 0 || width <= 0 || height <= 0 || bytes > Int.MAX_VALUE) throw PdfException(-5)
        val out = direct(bytes.toInt())
        call { Native.render(handle, data, dataLen, page.toLong(), scale, x, y, width, height, out, bytes) }
        return Pixels(width, height, out)
    }

    @Synchronized
    fun text(page: Int): PageText {
        val size = direct(16)
        call { Native.text(handle, data, dataLen, page.toLong(), size, 2) }
        val (bytes, count) = size.getLong(0).toInt() to size.getLong(8).toInt()
        val (text, starts, boxes) = Triple(direct(bytes), direct(count * 4), direct(count * 16))
        call { Native.textCopy(handle, data, dataLen, text, bytes.toLong(), starts, count.toLong(), boxes, count * 4L) }
        val raw = text.bytes(bytes)
        return PageText(String(raw), List(count) { i ->
            val start = starts.getInt(i * 4)
            val end = if (i + 1 < count) starts.getInt(i * 4 + 4) else bytes
            Char(String(raw, start, end - start), Rect(boxes.getFloat(i * 16), boxes.getFloat(i * 16 + 4), boxes.getFloat(i * 16 + 8), boxes.getFloat(i * 16 + 12)))
        })
    }

    /** Pages [first] up to [last], which is left out, as text. */
    fun export(first: Int = 0, last: Int = pageCount, format: Format = Format.Markdown): String =
        String(kept { Native.export(handle, data, dataLen, first.toLong(), last.toLong(), format.ordinal) }.rest())

    fun layers(): List<Layer> = kept { Native.layers(handle, data, dataLen) }.run { list { layer() } }

    /** Shows or hides the layer at that place in [layers], from now on. */
    @Synchronized
    fun showLayer(index: Int, shown: Boolean) {
        call { Native.showLayer(handle, data, dataLen, index.toLong(), if (shown) 1 else 0) }
    }

    /** Turns every page clockwise by quarter turns, on top of those before. Sizes, text, links and fields turn along. */
    @Synchronized
    fun turnView(quarters: Int) {
        call { Native.turnView(handle, data, dataLen, quarters) }
    }

    fun links(page: Int): List<Link> = kept { Native.links(handle, data, dataLen, page.toLong()) }.run { list { link() } }

    fun outline(): List<OutlineItem> = kept { Native.outline(handle, data, dataLen) }.run { list { outlineItem() } }

    /** The label of every page; empty when the document does not number its pages itself. */
    fun pageLabels(): List<String> = kept { Native.pageLabels(handle, data, dataLen) }.run { list { string() } }

    fun info(): Info = kept { Native.info(handle, data, dataLen) }.run { Info(string(), string(), string(), string(), string(), string(), string(), string()) }

    fun fields(page: Int): List<Field> = kept { Native.fields(handle, data, dataLen, page.toLong()) }.run { list { field() } }

    @Synchronized
    fun setText(field: Field, text: String) {
        val bytes = text.toByteArray()
        call { Native.setText(handle, data, dataLen, field.id.toLong(), direct(bytes.size).put(bytes), bytes.size.toLong()) }
    }

    /** Checks a box or picks a radio button, or takes that back. */
    @Synchronized
    fun setOn(field: Field, on: Boolean) {
        call { Native.setOn(handle, data, dataLen, field.id.toLong(), if (on) 1 else 0) }
    }

    /** Picks rows of a list, counted from 0. */
    @Synchronized
    fun setPicked(field: Field, rows: List<Int>) {
        val out = direct(rows.size * 4)
        rows.forEachIndexed { i, row -> out.putInt(i * 4, row) }
        call { Native.setPicked(handle, data, dataLen, field.id.toLong(), out, rows.size.toLong()) }
    }

    /** The bytes of the file with what was filled in. */
    fun save(): ByteArray = kept { Native.save(handle, data, dataLen) }.rest()

    private companion object {
        const val FONT_WANTED = -8L

        fun direct(size: Int): ByteBuffer = ByteBuffer.allocateDirect(size).order(ByteOrder.LITTLE_ENDIAN)

        fun ByteBuffer.bytes(size: Int) = ByteArray(size).also { (duplicate().rewind() as ByteBuffer).get(it) }

        fun check(code: Long): Long = if (code >= 0) code else throw if (code == -9L) PasswordNeeded() else PdfException(code)
    }
}

/** The fonts of this computer or phone. */
object SystemFonts {
    private val files: Map<String, File> by lazy {
        val home = System.getProperty("user.home") ?: ""
        val roots = listOf(
            "/system/fonts", "/System/Library/Fonts", "/Library/Fonts", "/usr/share/fonts", "/usr/local/share/fonts", "/run/current-system/sw/share/X11/fonts",
            "${System.getenv("WINDIR") ?: "C:\\Windows"}/Fonts", "$home/Library/Fonts", "$home/.local/share/fonts", "$home/.fonts",
        )
        val found = HashMap<String, File>()
        for (root in roots) for (file in File(root).walkTopDown()) if (file.isFile) found.putIfAbsent(file.name.lowercase(), file)
        found
    }

    fun find(names: List<String>): ByteArray? = names.firstNotNullOfOrNull { files[it.lowercase()] }?.readBytes()
}
