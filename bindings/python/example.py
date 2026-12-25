"""python3 example.py FILE.pdf [OUT.ppm]: prints what the file says about itself and draws page 1, and fills in its first text field."""
import sys

import blood_pdf

with blood_pdf.open(sys.argv[1]) as doc:
    info, text, page = doc.info(), doc.text(0), doc.render(0, scale=2)
    print(f"{doc.page_count} pages, title '{info.title}', {len(text.chars)} characters on page 1, {page.width}x{page.height} pixels")
    fields = doc.fields(0)
    print(f"{len(doc.links(0))} links and {len(fields)} fields on page 1, {len(doc.outline())} outline entries, {len(doc.page_labels())} page labels")
    field = next((f for f in fields if f.kind == "text" and f.id), None)
    if field:
        doc.set_field(field, "Hi")
        with blood_pdf.open(doc.save()) as saved:
            print(f"saved with '{next(f.value for f in saved.fields(0) if f.name == field.name)}' in {field.name}")
    markdown, layers = doc.export(0, 1), doc.layers()
    doc.turn_view(1)
    print(f"{len(markdown.encode())} bytes of Markdown on page 1, {len(layers)} layers, turned {doc.page_pixels(0)}")
    if len(sys.argv) > 2:
        with open(sys.argv[2], "wb") as out:
            out.write(b"P6 %d %d 255\n" % (page.width, page.height))
            rgb = bytearray(page.width * page.height * 3)
            for channel in range(3):
                rgb[channel::3] = page.rgba[channel::4]
            out.write(rgb)
