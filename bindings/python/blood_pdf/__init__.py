"""Reads and draws PDFs with the Blood PDF engine.

    import blood_pdf
    with blood_pdf.open("paper.pdf") as doc:
        page = doc.render(0, scale=2)      # page.rgba, page.width, page.height
        print(doc.text(0).text)

Pages count from 0. Positions are in points from the top left corner of the page as shown.
The shared library comes from `BLOOD_PDF_LIB`, or lies next to this file. A document may be used from any thread, one call at a
time; open the file again to draw on several threads at once, which Python's lock does not hold up.
"""
import ctypes, dataclasses, datetime, functools, os, pathlib, struct, sys, threading
from typing import Callable, NamedTuple, Optional, Sequence, Union

from ._native import Native

__all__ = ["open", "Document", "Error", "PasswordNeeded", "Bitmap", "Rect", "Char", "PageText", "Destination", "Link", "OutlineItem", "Info", "Field", "Layer", "Attachment", "NewFile"]

_FONT_WANTED, _PASSWORD_NEEDED = -8, -9
_REASONS = {
    -1: "not a readable PDF", -2: "no such page", -3: "buffer too small", -4: "unsupported PDF feature, or a value the field does not take",
    -5: "past a safety limit", -6: "the document is in use", -7: "the document is closed", -9: "needs a password, or another one", -100: "internal engine error",
}


class Error(Exception):
    """A call failed. `code` is the engine's number for the reason."""

    def __init__(self, code):
        super().__init__(_REASONS.get(code, f"error {code}"))
        self.code = code


class PasswordNeeded(Error):
    pass


class Rect(NamedTuple):
    x0: float
    y0: float
    x1: float
    y1: float


class Char(NamedTuple):
    """What one character of a page reads as, and where it is. Spaces and line ends that the page only leaves room for have an empty box."""
    text: str
    box: Rect


@dataclasses.dataclass
class PageText:
    text: str
    chars: list


@dataclasses.dataclass
class Bitmap:
    """Premultiplied RGBA, `width * 4` bytes a row."""
    width: int
    height: int
    rgba: bytearray

    def recolor(self, paper, ink):
        """Puts the page on paper of another color, with `ink` for black, both 0xRRGGBB."""
        _native().lib.blood_thread_enter()
        Document._check(_native().recolor((ctypes.c_uint8 * len(self.rgba)).from_buffer(self.rgba), paper, ink))

    def to_pil(self):
        from PIL import Image
        return Image.frombuffer("RGBA", (self.width, self.height), self.rgba, "raw", "RGBA", 0, 1)


class Destination(NamedTuple):
    """`fit` is "keep", "zoom", "page", "width", "height" or "area". `x` and `y` are None when left open."""
    page: int
    x: Optional[float]
    y: Optional[float]
    fit: str
    zoom: Optional[float]
    area: Optional[Rect]


class File(NamedTuple):
    path: str
    page: Optional[int]


Target = Union[None, Destination, str, File]


class Link(NamedTuple):
    """`target` is a Destination, a web address, a File, or None. Check an address before opening it: it may have any scheme."""
    areas: list
    target: Target


class OutlineItem(NamedTuple):
    title: str
    depth: int
    open: bool
    bold: bool
    italic: bool
    color: int
    target: Target


class Info(NamedTuple):
    title: str
    author: str
    subject: str
    keywords: str
    creator: str
    producer: str
    created: str
    modified: str


class Layer(NamedTuple):
    shown: bool
    name: str


class Attachment(NamedTuple):
    """A file that the document carries. `page` is the page it is pinned to, or None."""
    name: str
    description: str
    type: str
    created: str
    modified: str
    size: int
    page: Optional[int]


class Field(NamedTuple):
    """`kind` is "text", "check", "radio", "button", "list", "combo" or "signature"; `id` is 0 when the field cannot be changed."""
    id: int
    kind: str
    name: str
    label: str
    value: str
    area: Rect
    options: list
    picked: list
    on: bool
    read_only: bool
    required: bool
    multiline: bool
    password: bool
    several: bool
    editable: bool
    limit: Optional[int]


class Request(NamedTuple):
    """What a form asks for. `kind` is "alert", "beep", "page", "print", "open", "submit" or "focus"; `text` is the message, the address or
    the field. Ask the reader before opening, printing or sending anything: scripts in the file decide what comes here."""
    kind: str
    text: str = ""
    page: int = 0
    format: str = ""
    fields: Sequence[str] = ()
    empty: bool = False


class _Reader:
    """Reads the records that render/records.blood writes."""

    def __init__(self, data):
        self.data, self.at = data, 0

    def take(self, form):
        values = struct.unpack_from("<" + form, self.data, self.at)
        self.at += struct.calcsize("<" + form)
        return values

    def u32(self):
        return self.take("I")[0]

    def string(self):
        size = self.u32()
        self.at += size
        return self.data[self.at - size:self.at].decode()

    def list(self, item):
        return [item() for _ in range(self.u32())]

    def rect(self):
        return Rect(*self.take("4f"))

    def target(self):
        kind = self.take("B")[0]
        if kind == 1:
            page, x, y, fit, a, b = self.take("IffBff")
            fit = ("keep", "zoom", "page", "width", "height", "area")[fit]
            return Destination(page, None if x != x else x, None if y != y else y, fit, a if fit == "zoom" else None, Rect(x, y, a, b) if fit == "area" else None)
        if kind == 2:
            return self.string()
        if kind == 3:
            path, page = self.string(), self.u32()
            return File(path, None if page == 0xffffffff else page)
        return None

    def link(self):
        return Link(self.list(self.rect), self.target())

    def outline_item(self):
        depth, flags, color = self.take("IBI")
        return OutlineItem(self.string(), depth, bool(flags & 1), bool(flags & 2), bool(flags & 4), color, self.target())

    def request(self):
        kind, number = self.take("BI")
        text, format, fields = self.string(), self.string(), self.list(self.string)
        kind = ("alert", "beep", "page", "print", "open", "submit", "focus")[kind]
        return Request(kind, text, number if kind == "page" else 0, format, fields, kind == "submit" and number == 1)

    def field(self):
        id, kind, flags = self.take("IBB")
        area, limit = self.rect(), self.u32()
        name, label, value = self.string(), self.string(), self.string()
        options, picked = self.list(self.string), self.list(self.u32)
        on, *rest = (bool(flags >> bit & 1) for bit in range(7))
        kind = ("text", "check", "radio", "button", "list", "combo", "signature")[kind]
        return Field(id, kind, name, label, value, area, options, picked, on, *rest, limit or None)


@functools.lru_cache(None)
def _native():
    name = {"win32": "pdfrender.dll", "darwin": "libpdfrender.dylib"}.get(sys.platform, "libpdfrender.so")
    return Native(ctypes.CDLL(os.environ.get("BLOOD_PDF_LIB") or str(pathlib.Path(__file__).with_name(name))))


@functools.lru_cache(None)
def _font_files():
    home = pathlib.Path.home()
    roots = ["/System/Library/Fonts", "/Library/Fonts", "/usr/share/fonts", "/usr/local/share/fonts", "/run/current-system/sw/share/X11/fonts", "/system/fonts",
             os.path.join(os.environ.get("WINDIR", "C:\\Windows"), "Fonts"), home / "Library/Fonts", home / ".local/share/fonts", home / ".fonts"]
    found = {}
    for root in roots:
        for folder, _, files in os.walk(root):
            for file in files:
                found.setdefault(file.lower(), os.path.join(folder, file))
    return found


@functools.lru_cache(None)
def system_font(names):
    """The first of the font files `names` that this system has, or None."""
    for name in names:
        path = _font_files().get(name.lower())
        if path:
            try:
                return pathlib.Path(path).read_bytes()
            except OSError:
                pass
    return None


def open(file, password="", fonts: Callable = system_font):
    """Opens a path or the bytes of a file. `fonts` finds fonts that the file does not carry: it gets a tuple of file names, best
    first, and answers the bytes of one, or None."""
    data = bytes(file) if isinstance(file, (bytes, bytearray, memoryview)) else pathlib.Path(file).read_bytes()
    return Document(data, password, fonts)


class Document:
    def __init__(self, data, password="", fonts=system_font):
        self._native, self._data, self._fonts, self._lock = _native(), data, fonts, threading.Lock()
        self._handle = ctypes.c_uint64()
        self._native.lib.blood_thread_enter()
        self.page_count = self._check(self._native.open(data, password.encode(), ctypes.byref(self._handle)))

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def __del__(self):
        if getattr(self, "_handle", None):
            self.close()

    def __len__(self):
        return self.page_count

    def close(self):
        with self._lock:
            if self._handle:
                self._native.lib.blood_thread_enter()
                self._native.close(self._handle)
                self._handle = ctypes.c_uint64()

    @staticmethod
    def _check(code):
        if code < 0:
            raise (PasswordNeeded if code == _PASSWORD_NEEDED else Error)(code)
        return code

    def _supply_font(self):
        slot = self._check(self._native.font_wanted(self._handle, self._data))
        names = ctypes.create_string_buffer(1024)
        size = self._check(self._native.font_files(slot, names))
        font = self._fonts(tuple(names.raw[:size].decode().split("|"))) or b""
        self._check(self._native.add_font(self._handle, self._data, slot, font))

    def _call(self, function, *args):
        """Calls again for each font the page turns out to need. The caller holds the lock."""
        self._native.lib.blood_thread_enter()
        while (code := function(self._handle, self._data, *args)) == _FONT_WANTED:
            self._supply_font()
        return self._check(code)

    def _kept(self, function, *args):
        with self._lock:
            out = (ctypes.c_uint8 * self._call(function, *args))()
            self._call(self._native.copy, out)
        return bytes(out)

    def page_size(self, page):
        """Width and height in points."""
        size = (ctypes.c_double * 2)()
        with self._lock:
            self._call(self._native.page_size, page, size)
        return tuple(size)

    def page_pixels(self, page, scale=1.0):
        return tuple(max(1, int(points * scale + 0.999999)) for points in self.page_size(page))

    def render(self, page, scale=1.0, tile=None):
        """Draws a page on white at `scale` pixels per point, or only the pixels `tile`, (x, y, width, height), of it."""
        x, y, width, height = tile or (0, 0, *self.page_pixels(page, scale))
        rgba = bytearray(width * height * 4)
        with self._lock:
            self._call(self._native.render, page, scale, x, y, width, height, (ctypes.c_uint8 * len(rgba)).from_buffer(rgba))
        return Bitmap(width, height, rgba)

    def text(self, page):
        size = (ctypes.c_uint64 * 2)()
        with self._lock:
            self._call(self._native.text, page, size)
            text, starts, boxes = (ctypes.c_uint8 * size[0])(), (ctypes.c_uint32 * size[1])(), (ctypes.c_float * (size[1] * 4))()
            self._call(self._native.text_copy, text, starts, boxes)
        raw, starts = bytes(text), [*starts, size[0]]
        return PageText(raw.decode(), [Char(raw[starts[i]:starts[i + 1]].decode(), Rect(*boxes[i * 4:i * 4 + 4])) for i in range(size[1])])

    def export(self, first=0, last=None, format="markdown"):
        """Pages `first` up to `last`, which is left out, as "text", "markdown" or "html"."""
        last = self.page_count if last is None else last
        return self._kept(self._native.export, first, last, ("text", "markdown", "html").index(format)).decode()

    def layers(self):
        reader = _Reader(self._kept(self._native.layers))
        return reader.list(lambda: Layer(reader.take("?")[0], reader.string()))

    def show_layer(self, index, shown):
        """Shows or hides the layer at that place in `layers`, from now on."""
        with self._lock:
            self._call(self._native.show_layer, index, shown)

    def turn_view(self, quarters):
        """Turns every page clockwise by quarter turns, on top of those before. Sizes, text, links and fields turn along."""
        with self._lock:
            self._call(self._native.turn_view, quarters)

    def links(self, page):
        reader = _Reader(self._kept(self._native.links, page))
        return reader.list(reader.link)

    def outline(self):
        reader = _Reader(self._kept(self._native.outline))
        return reader.list(reader.outline_item)

    def page_labels(self):
        """The label of every page; empty when the document does not number its pages itself."""
        reader = _Reader(self._kept(self._native.page_labels))
        return reader.list(reader.string)

    def info(self):
        reader = _Reader(self._kept(self._native.info))
        return Info(*(reader.string() for _ in Info._fields))

    def fields(self, page):
        reader = _Reader(self._kept(self._native.fields, page))
        return reader.list(reader.field)

    def attachments(self):
        reader = _Reader(self._kept(self._native.attachments))

        def attachment():
            *texts, (size, page) = *(reader.string() for _ in range(5)), reader.take("QI")
            return Attachment(*texts, size, None if page == 0xffffffff else page)
        return reader.list(attachment)

    def attachment(self, index):
        """The bytes of the attachment at that place in `attachments`."""
        return self._kept(self._native.attachment, index)

    def set_field(self, field, value):
        """Fills in a field that `fields` answered: text, True or False for a box or radio button, or a list of rows for a list."""
        with self._lock:
            if isinstance(value, bool):
                self._call(self._native.set_on, field.id, value)
            elif isinstance(value, str):
                self._call(self._native.set_text, field.id, value.encode())
            else:
                self._call(self._native.set_picked, field.id, (ctypes.c_uint32 * len(value))(*value))

    def start(self, now=None):
        """Runs the scripts that the form has for the moment it is opened. `now` is a `datetime` on the reader's clock."""
        now = (now or datetime.datetime.now()).replace(tzinfo=None)
        with self._lock:
            self._call(self._native.start, (now - datetime.datetime(1970, 1, 1)).total_seconds() * 1000)

    def press(self, field):
        """Does what a click on a push button asks for. See `take_requests` too."""
        with self._lock:
            self._call(self._native.press, field.id)

    def reset(self):
        """Puts every field back to what the form starts with."""
        with self._lock:
            self._call(self._native.reset)

    def take_requests(self):
        """What the form asked for since the last call, such as a message on why `set_field` was refused."""
        reader = _Reader(self._kept(self._native.requests))
        return reader.list(reader.request)

    def submission(self, request):
        """The data that a "submit" request wants sent to its address. Nothing is sent."""
        format = {"HTML": 0, "FDF": 1, "XFDF": 2, "PDF": 3}.get(request.format, 1)
        return self._kept(self._native.submission, format, b"".join(name.encode() + b"\0" for name in request.fields), request.empty)

    def save(self):
        """The bytes of the file with what was filled in."""
        return self._kept(self._native.save)


class NewFile:
    """Puts a new file together from pages of others: merges, splits, reorders and turns them.

        new = blood_pdf.NewFile()
        new.add(first)
        new.add(second, pages=[2, 0], turn=1)
        pathlib.Path("out.pdf").write_bytes(new.save())

    Whatever holds for the whole file, such as its title or `make_smaller`, comes before the first `add`. A file can be saved once.
    """
    _DETAILS = ("title", "author", "subject", "keywords", "creator", "producer", "created", "modified")

    def __init__(self):
        self._native, self._handle, self._order = _native(), ctypes.c_uint64(), []
        self._run(self._native.edit_new, ctypes.byref(self._handle))

    def __del__(self):
        if getattr(self, "_handle", None):
            self._run(self._native.edit_close, self._handle)

    def _run(self, function, *args):
        self._native.lib.blood_thread_enter()
        return Document._check(function(*args))

    def add(self, document, pages=None, turn=0):
        """Adds the pages with these numbers, or all, turned clockwise by quarter turns. Add each document once, with every page you want of
        it. Fails when fields were filled in: add what `Document.save` answers instead."""
        pages = list(range(document.page_count) if pages is None else pages)
        picks = [n for page in pages for n in (page, turn % 4)]
        with document._lock:
            if not document._handle:
                raise Error(-7)
            first = self._run(self._native.edit_take, self._handle, document._handle, document._data, (ctypes.c_uint32 * len(picks))(*picks))
        self._order += range(first, first + len(pages))

    def add_blank(self, width=595, height=842):
        """Adds an empty page of that size in points."""
        self._order.append(self._run(self._native.edit_blank, self._handle, width, height))

    def attach(self, name, body, type="", description=""):
        self._run(self._native.edit_attach, self._handle, name.encode(), type.encode(), description.encode(), body)

    def set_detail(self, name, text):
        """Sets "title", "author", "subject", "keywords", "creator", "producer", "created" or "modified". Empty text takes it away. Dates are
        like "2024-05-31T09:30:00+02:00". Call this before `add`."""
        self._run(self._native.edit_detail, self._handle, self._DETAILS.index(name), text.encode())

    def unlock(self):
        """Writes the file without encryption. Else it is protected as the first document added is. Call this before `add`."""
        self._run(self._native.edit_unlock, self._handle)

    def make_smaller(self, dots_per_inch=150, quality=75):
        """Compresses everything again, and brings images down to that many pixels per inch unless it is 0. Call this before `add`."""
        self._run(self._native.edit_smaller, self._handle, dots_per_inch, quality)

    def save(self):
        self._run(self._native.edit_order, self._handle, (ctypes.c_uint32 * len(self._order))(*self._order))
        out = (ctypes.c_uint8 * self._run(self._native.edit_finish, self._handle))()
        self._run(self._native.edit_copy, self._handle, out)
        return bytes(out)
