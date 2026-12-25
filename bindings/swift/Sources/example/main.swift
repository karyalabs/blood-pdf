// example FILE.pdf [OUT.ppm]: prints what the file says about itself, draws page 1, and fills in its first text field.
import BloodPDF
import Foundation

let doc = try Document(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))
let page = try doc.render(0, scale: 2)
let fields = try doc.fields(0)
print("\(doc.pageCount) pages, title '\(try doc.info().title)', \(try doc.text(0).characters.count) characters on page 1, \(page.width)x\(page.height) pixels")
print("\(try doc.links(0).count) links and \(fields.count) fields on page 1, \(try doc.outline().count) outline entries, \(try doc.pageLabels().count) page labels")
if let field = fields.first(where: { $0.kind == .text && $0.id != 0 }) {
    try doc.set(field, text: "Hi")
    let saved = try Document(data: doc.save())
    print("saved with '\(try saved.fields(0).first { $0.name == field.name }?.value ?? "")' in \(field.name)")
}
let (markdown, layers) = (try doc.export(0..<1), try doc.layers())
try doc.turnView(quarters: 1)
let turned = try doc.pagePixels(0)
print("\(markdown.utf8.count) bytes of Markdown on page 1, \(layers.count) layers, turned (\(turned.width), \(turned.height))")
if CommandLine.arguments.count > 2 {
    var out = Data("P6 \(page.width) \(page.height) 255\n".utf8)
    for i in stride(from: 0, to: page.rgba.count, by: 4) { out.append(contentsOf: page.rgba[i..<i + 3]) }
    try out.write(to: URL(fileURLWithPath: CommandLine.arguments[2]))
}
