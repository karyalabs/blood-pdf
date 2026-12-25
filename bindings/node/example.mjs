// node example.mjs FILE.pdf [OUT.ppm]: prints what the file says about itself and draws page 1, and fills in its first text field.
import { readFileSync, writeFileSync } from "node:fs";
import { load } from "./index.mjs";

const [file, out] = process.argv.slice(2);
const pdf = await load();
const doc = pdf.open(readFileSync(file));
const page = doc.render(0, { scale: 2 });
console.log(`${doc.pageCount} pages, title '${doc.info().title}', ${doc.text(0).chars.length} characters on page 1, ${page.width}x${page.height} pixels`);
const fields = doc.fields(0);
console.log(`${doc.links(0).length} links and ${fields.length} fields on page 1, ${doc.outline().length} outline entries, ${doc.pageLabels().length} page labels`);
const field = fields.find((f) => f.kind === "text" && f.id);
if (field) {
  doc.setField(field, "Hi");
  const saved = pdf.open(doc.save());
  console.log(`saved with '${saved.fields(0).find((f) => f.name === field.name).value}' in ${field.name}`);
}
const markdown = doc.export({ last: 1 }), layers = doc.layers();
doc.turnView(1);
const turned = doc.pagePixels(0);
console.log(`${Buffer.byteLength(markdown)} bytes of Markdown on page 1, ${layers.length} layers, turned (${turned.width}, ${turned.height})`);
if (out) {
  const rgb = Buffer.alloc(page.width * page.height * 3);
  for (let i = 0; i < rgb.length / 3; i++) for (let c = 0; c < 3; c++) rgb[i * 3 + c] = page.data[i * 4 + c];
  writeFileSync(out, Buffer.concat([Buffer.from(`P6 ${page.width} ${page.height} 255\n`), rgb]));
}
