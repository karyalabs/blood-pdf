// Prints what a file says about itself and draws page 1, and fills in its first text field: LIBRARY FILE.pdf [OUT.png]
import dev.karyalabs.bloodpdf.Document
import dev.karyalabs.bloodpdf.FieldKind
import java.awt.image.BufferedImage
import java.io.File
import javax.imageio.ImageIO

fun main(args: Array<String>) {
    System.load(File(args[0]).absolutePath)
    Document(File(args[1]).readBytes()).use { doc ->
        val page = doc.render(0, 2.0)
        println("${doc.pageCount} pages, title '${doc.info().title}', ${doc.text(0).chars.size} characters on page 1, ${page.width}x${page.height} pixels")
        val fields = doc.fields(0)
        println("${doc.links(0).size} links and ${fields.size} fields on page 1, ${doc.outline().size} outline entries, ${doc.pageLabels().size} page labels")
        fields.find { it.kind == FieldKind.Text && it.id != 0 }?.let { field ->
            doc.setText(field, "Hi")
            Document(doc.save()).use { saved -> println("saved with '${saved.fields(0).first { it.name == field.name }.value}' in ${field.name}") }
        }
        val (markdown, layers) = doc.export(0, 1) to doc.layers()
        doc.turnView(1)
        println("${markdown.toByteArray().size} bytes of Markdown on page 1, ${layers.size} layers, turned ${doc.pagePixels(0)}")
        if (args.size > 2) {
            val image = BufferedImage(page.width, page.height, BufferedImage.TYPE_INT_RGB)
            for (y in 0 until page.height) for (x in 0 until page.width) {
                val at = (y * page.width + x) * 4
                val (r, g, b) = List(3) { page.rgba.get(at + it).toInt() and 255 }
                image.setRGB(x, y, (r shl 16) or (g shl 8) or b)
            }
            ImageIO.write(image, "png", File(args[2]))
        }
    }
}
