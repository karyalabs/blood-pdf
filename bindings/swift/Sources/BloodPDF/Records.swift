public struct Rect: Sendable, Equatable {
    public let x0: Float, y0: Float, x1: Float, y1: Float
}

/// Where a link or an outline entry leads.
public enum Target: Sendable, Equatable {
    /// How large to show the page.
    public enum Fit: Sendable, Equatable { case keep, zoom(Float), page, width, height, area(Rect) }

    case nothing
    /// `x` and `y` are nil when left open.
    case page(Int, x: Float?, y: Float?, fit: Fit)
    /// An address may have any scheme, so check it before opening it.
    case uri(String)
    case file(path: String, page: Int?)
}

public struct Link: Sendable {
    /// More than one when the link's text breaks across lines.
    public let areas: [Rect]
    public let target: Target
}

public struct OutlineItem: Sendable {
    public let title: String
    /// 0 for the top level. An item's children follow it, one deeper.
    public let depth: Int
    public let open: Bool, bold: Bool, italic: Bool
    /// 0xRRGGBB.
    public let color: UInt32
    public let target: Target
}

public struct Info: Sendable {
    public let title: String, author: String, subject: String, keywords: String
    public let creator: String, producer: String, created: String, modified: String
}

public struct Layer: Sendable {
    public let shown: Bool
    public let name: String
}

public struct Field: Sendable {
    public enum Kind: UInt8, Sendable { case text, check, radio, button, list, combo, signature }

    /// 0 when the field cannot be changed.
    public let id: UInt32
    public let kind: Kind
    public let area: Rect
    /// The most characters a text field takes.
    public let limit: Int?
    public let name: String, label: String, value: String
    public let options: [String]
    public let picked: [Int]
    public let on: Bool, readOnly: Bool, required: Bool, multiline: Bool, password: Bool, several: Bool, editable: Bool
}

/// Reads the records that render/records.blood writes.
struct Reader {
    private let data: [UInt8]
    private var at = 0

    init(_ data: [UInt8]) { self.data = data }

    mutating func u8() -> UInt8 { at += 1; return data[at - 1] }
    mutating func u32() -> UInt32 { (0..<4).reduce(0) { $0 | UInt32(u8()) << (8 * UInt32($1)) } }
    mutating func f32() -> Float { Float(bitPattern: u32()) }
    mutating func string() -> String {
        let size = Int(u32())
        at += size
        return String(decoding: data[at - size..<at], as: UTF8.self)
    }
    mutating func list<T>(_ item: (inout Reader) -> T) -> [T] {
        let count = Int(u32())
        return (0..<count).map { _ in item(&self) }
    }
    mutating func rect() -> Rect { Rect(x0: f32(), y0: f32(), x1: f32(), y1: f32()) }

    mutating func target() -> Target {
        switch u8() {
        case 1:
            let (page, x, y, kind, a, b) = (Int(u32()), f32(), f32(), u8(), f32(), f32())
            let fit: Target.Fit = switch kind {
            case 1: .zoom(a)
            case 2: .page
            case 3: .width
            case 4: .height
            case 5: .area(Rect(x0: x, y0: y, x1: a, y1: b))
            default: .keep
            }
            return .page(page, x: x.isNaN ? nil : x, y: y.isNaN ? nil : y, fit: fit)
        case 2: return .uri(string())
        case 3:
            let (path, page) = (string(), u32())
            return .file(path: path, page: page == .max ? nil : Int(page))
        default: return .nothing
        }
    }

    mutating func link() -> Link { Link(areas: list { $0.rect() }, target: target()) }

    mutating func outlineItem() -> OutlineItem {
        let (depth, flags, color) = (Int(u32()), u8(), u32())
        return OutlineItem(title: string(), depth: depth, open: flags & 1 != 0, bold: flags & 2 != 0, italic: flags & 4 != 0, color: color, target: target())
    }

    mutating func field() -> Field {
        let (id, kind, flags, area, limit) = (u32(), u8(), u8(), rect(), Int(u32()))
        func has(_ bit: UInt8) -> Bool { flags & bit != 0 }
        return Field(
            id: id, kind: Field.Kind(rawValue: kind) ?? .button, area: area, limit: limit == 0 ? nil : limit, name: string(), label: string(), value: string(),
            options: list { $0.string() }, picked: list { Int($0.u32()) },
            on: has(1), readOnly: has(2), required: has(4), multiline: has(8), password: has(16), several: has(32), editable: has(64))
    }
}
