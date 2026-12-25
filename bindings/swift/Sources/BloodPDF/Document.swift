import CBloodPDF
import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif

/// Why a call failed.
public enum PDFError: Error, Equatable {
    case unreadable, noSuchPage, tooLarge, closed, passwordNeeded
    /// A PDF feature the engine does not have, or a value the field does not take.
    case unsupported
    /// A bug in the engine.
    case `internal`(code: Int64)

    init(_ code: Int64) {
        switch code {
        case -1: self = .unreadable
        case -2: self = .noSuchPage
        case -4: self = .unsupported
        case -5: self = .tooLarge
        case -7: self = .closed
        case -9: self = .passwordNeeded
        default: self = .internal(code: code)
        }
    }
}

/// Premultiplied RGBA, `width * 4` bytes a row.
public struct Bitmap: Sendable {
    public let width: Int, height: Int
    public private(set) var rgba: [UInt8]

    /// Puts the page on paper of another color, with `ink` for black, both 0xRRGGBB.
    public mutating func recolor(paper: UInt32, ink: UInt32) {
        _ = blood_thread_enter()
        _ = pdfr_recolor(&rgba, rgba.count, paper, ink)
    }

    #if canImport(CoreGraphics)
    public var cgImage: CGImage? {
        guard let provider = CGDataProvider(data: Data(rgba) as CFData), let space = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        return CGImage(
            width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4, space: space,
            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    }
    #endif
}

public struct PageText: Sendable {
    /// What one character of a page reads as, and where it is. Spaces and line ends that the page only leaves room for have an empty box.
    public struct Character: Sendable {
        public let text: String
        public let box: Rect
    }

    public let text: String
    public let characters: [Character]
}

/// An open PDF. Pages count from 0; positions are in points from the top left corner of the page as shown.
///
/// Any thread may use a document, one call at a time. Open the file again to draw on several threads at once.
public final class Document: @unchecked Sendable {
    /// Finds fonts that a file does not carry: gets the names of font files, best first, and answers the bytes of one or nil.
    public typealias Fonts = @Sendable ([String]) -> Data?

    public let pageCount: Int
    private let data: [UInt8]
    private let fonts: Fonts
    private let lock = NSLock()
    private var handle: UInt64 = 0

    public convenience init(contentsOf url: URL, password: String = "", fonts: @escaping Fonts = SystemFonts.find) throws {
        try self.init(data: Data(contentsOf: url), password: password, fonts: fonts)
    }

    public init(data: Data, password: String = "", fonts: @escaping Fonts = SystemFonts.find) throws {
        self.data = [UInt8](data)
        self.fonts = fonts
        let secret = Array(password.utf8)
        var opened: UInt64 = 0
        _ = blood_thread_enter()
        let pages = Self.checked(pdfr_open(self.data, self.data.count, secret, secret.count, &opened))
        if pages < 0 { throw PDFError(pages) }
        pageCount = Int(pages)
        handle = opened
    }

    deinit { close() }

    public func close() {
        lock.withLock {
            guard handle != 0 else { return }
            _ = blood_thread_enter()
            _ = pdfr_close(handle)
            handle = 0
        }
    }

    /// A call that hits a bug in the engine answers 0 and leaves a trap code.
    private static func checked(_ code: Int64) -> Int64 { code == 0 && blood_last_trap_code() != 0 ? -100 : code }

    private func supplyFont() -> Int64 {
        let slot = Self.checked(pdfr_font_wanted(handle, data, data.count))
        if slot < 0 { return slot }
        var names = [UInt8](repeating: 0, count: 1024)
        let size = Self.checked(pdfr_font_files(UInt64(slot), &names, names.count))
        if size < 0 { return size }
        let font = [UInt8](fonts(String(decoding: names[..<Int(size)], as: UTF8.self).split(separator: "|").map(String.init)) ?? Data())
        return Self.checked(pdfr_add_font(handle, data, data.count, UInt64(slot), font, font.count))
    }

    /// Runs `call` again for each font the page turns out to need. The caller holds the lock.
    @discardableResult
    private func run(_ call: () -> Int64) throws -> Int64 {
        guard handle != 0 else { throw PDFError.closed }
        _ = blood_thread_enter()
        var code = Self.checked(call())
        while code == -8 {
            code = supplyFont()
            if code == 0 { code = Self.checked(call()) }
        }
        if code < 0 { throw PDFError(code) }
        return code
    }

    private func kept(_ call: () -> Int64) throws -> [UInt8] {
        try lock.withLock {
            var out = [UInt8](repeating: 0, count: Int(try run(call)))
            try run { pdfr_copy(handle, data, data.count, &out, out.count) }
            return out
        }
    }

    /// In points.
    public func pageSize(_ page: Int) throws -> (width: Double, height: Double) {
        var size = [0.0, 0.0]
        try lock.withLock { _ = try run { pdfr_page_size(handle, data, data.count, UInt64(page), &size, 2) } }
        return (size[0], size[1])
    }

    public func pagePixels(_ page: Int, scale: Double = 1) throws -> (width: Int, height: Int) {
        let size = try pageSize(page)
        func pixels(_ points: Double) -> Int { max(1, Int(points * scale + 0.999999)) }
        return (pixels(size.width), pixels(size.height))
    }

    /// Draws a page on white at `scale` pixels per point.
    public func render(_ page: Int, scale: Double = 1) throws -> Bitmap {
        let size = try pagePixels(page, scale: scale)
        return try render(page, scale: scale, x: 0, y: 0, width: size.width, height: size.height)
    }

    /// Draws only some pixels of a page.
    public func render(_ page: Int, scale: Double, x: Int, y: Int, width: Int, height: Int) throws -> Bitmap {
        guard let x = UInt32(exactly: x), let y = UInt32(exactly: y), let w = UInt32(exactly: width), let h = UInt32(exactly: height) else { throw PDFError.tooLarge }
        let rgba = try lock.withLock {
            try [UInt8](unsafeUninitializedCapacity: width * height * 4) { out, count in
                // The engine writes every byte or fails.
                try run { pdfr_render(handle, data, data.count, UInt64(page), scale, x, y, w, h, out.baseAddress, out.count) }
                count = width * height * 4
            }
        }
        return Bitmap(width: width, height: height, rgba: rgba)
    }

    public func text(_ page: Int) throws -> PageText {
        try lock.withLock {
            var size: [UInt64] = [0, 0]
            try run { pdfr_text(handle, data, data.count, UInt64(page), &size, 2) }
            let (bytes, count) = (Int(size[0]), Int(size[1]))
            var text = [UInt8](repeating: 0, count: bytes)
            var starts = [UInt32](repeating: 0, count: count)
            var boxes = [Float](repeating: 0, count: count * 4)
            try run { pdfr_text_copy(handle, data, data.count, &text, bytes, &starts, count, &boxes, count * 4) }
            return PageText(text: String(decoding: text, as: UTF8.self), characters: (0..<count).map { i in
                let end = i + 1 < count ? Int(starts[i + 1]) : bytes
                return .init(
                    text: String(decoding: text[Int(starts[i])..<end], as: UTF8.self),
                    box: Rect(x0: boxes[i * 4], y0: boxes[i * 4 + 1], x1: boxes[i * 4 + 2], y1: boxes[i * 4 + 3]))
            })
        }
    }

    public enum Format: UInt32, Sendable { case text, markdown, html }

    /// Some pages as text; all of them when `pages` is nil.
    public func export(_ pages: Range<Int>? = nil, as format: Format = .markdown) throws -> String {
        let pages = pages ?? 0..<pageCount
        let text = try kept { pdfr_export(handle, data, data.count, UInt64(pages.lowerBound), UInt64(pages.upperBound), format.rawValue) }
        return String(decoding: text, as: UTF8.self)
    }

    public func layers() throws -> [Layer] {
        var reader = Reader(try kept { pdfr_layers(handle, data, data.count) })
        return reader.list { Layer(shown: $0.u8() == 1, name: $0.string()) }
    }

    /// Shows or hides the layer at that place in `layers`, from now on.
    public func showLayer(_ index: Int, _ shown: Bool) throws {
        try lock.withLock { _ = try run { pdfr_show_layer(handle, data, data.count, UInt64(index), shown ? 1 : 0) } }
    }

    /// Turns every page clockwise by quarter turns, on top of those before. Sizes, text, links and fields turn along.
    public func turnView(quarters: Int) throws {
        try lock.withLock { _ = try run { pdfr_turn_view(handle, data, data.count, Int32(quarters % 4)) } }
    }

    public func links(_ page: Int) throws -> [Link] {
        var reader = Reader(try kept { pdfr_links(handle, data, data.count, UInt64(page)) })
        return reader.list { $0.link() }
    }

    public func outline() throws -> [OutlineItem] {
        var reader = Reader(try kept { pdfr_outline(handle, data, data.count) })
        return reader.list { $0.outlineItem() }
    }

    /// The label of every page; empty when the document does not number its pages itself.
    public func pageLabels() throws -> [String] {
        var reader = Reader(try kept { pdfr_page_labels(handle, data, data.count) })
        return reader.list { $0.string() }
    }

    public func info() throws -> Info {
        var r = Reader(try kept { pdfr_info(handle, data, data.count) })
        return Info(
            title: r.string(), author: r.string(), subject: r.string(), keywords: r.string(),
            creator: r.string(), producer: r.string(), created: r.string(), modified: r.string())
    }

    public func fields(_ page: Int) throws -> [Field] {
        var reader = Reader(try kept { pdfr_fields(handle, data, data.count, UInt64(page)) })
        return reader.list { $0.field() }
    }

    public func set(_ field: Field, text: String) throws {
        let bytes = Array(text.utf8)
        try lock.withLock { _ = try run { pdfr_set_text(handle, data, data.count, UInt64(field.id), bytes, bytes.count) } }
    }

    /// Checks a box or picks a radio button, or takes that back.
    public func set(_ field: Field, on: Bool) throws {
        try lock.withLock { _ = try run { pdfr_set_on(handle, data, data.count, UInt64(field.id), on ? 1 : 0) } }
    }

    /// Picks rows of a list, counted from 0.
    public func set(_ field: Field, picked: [Int]) throws {
        let rows = picked.map { UInt32(clamping: $0) }
        try lock.withLock { _ = try run { pdfr_set_picked(handle, data, data.count, UInt64(field.id), rows, rows.count) } }
    }

    /// The file with what was filled in.
    public func save() throws -> Data { Data(try kept { pdfr_save(handle, data, data.count) }) }
}

/// The fonts of this computer or phone.
public enum SystemFonts {
    private static let files: [String: URL] = {
        var found: [String: URL] = [:]
        let home = NSHomeDirectory()
        for root in ["/System/Library/Fonts", "/Library/Fonts", "/usr/share/fonts", "/usr/local/share/fonts", home + "/Library/Fonts", home + "/.local/share/fonts"] {
            guard let walk = FileManager.default.enumerator(at: URL(fileURLWithPath: root), includingPropertiesForKeys: nil) else { continue }
            for case let url as URL in walk where found[url.lastPathComponent.lowercased()] == nil { found[url.lastPathComponent.lowercased()] = url }
        }
        return found
    }()

    @Sendable public static func find(_ names: [String]) -> Data? {
        for name in names {
            if let url = files[name.lowercased()], let font = try? Data(contentsOf: url) { return font }
        }
        return nil
    }
}
