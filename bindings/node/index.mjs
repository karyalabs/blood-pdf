// Reads and draws PDFs with the Blood PDF engine, compiled to WebAssembly: one file for Node, Deno, Bun and browsers on any
// processor, with nothing to compile on the machine it runs on.
//
//     import { load } from "./index.mjs";
//     const pdf = await load();
//     const doc = pdf.open(bytes);
//     const { width, height, data } = doc.render(0, { scale: 2 });
//
// Pages count from 0. Positions are in points from the top left corner of the page as shown.
import * as native from "./native.mjs";

const FONT_WANTED = -8;
const PASSWORD_NEEDED = -9;
const REASONS = {
  [-1]: "not a readable PDF", [-2]: "no such page", [-3]: "buffer too small", [-4]: "unsupported PDF feature, or a value the field does not take",
  [-5]: "past a safety limit", [-7]: "the document is closed", [-9]: "needs a password, or another one", [-100]: "internal engine error",
};
const FITS = ["keep", "zoom", "page", "width", "height", "area"];
const KINDS = ["text", "check", "radio", "button", "list", "combo", "signature"];
const FORMATS = ["text", "markdown", "html"];
const EMPTY = { ptr: 0, len: 0 };

export class PdfError extends Error {
  constructor(code, options) {
    super(REASONS[code] ?? `error ${code}`, options);
    this.name = "PdfError";
    this.code = code;
  }
  get passwordNeeded() { return this.code === PASSWORD_NEEDED; }
}

/** Reads the records that render/records.blood writes. */
class Reader {
  constructor(bytes) { this.bytes = bytes; this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length); this.at = 0; }
  u8() { return this.view.getUint8(this.at++); }
  u32() { this.at += 4; return this.view.getUint32(this.at - 4, true); }
  f32() { this.at += 4; return this.view.getFloat32(this.at - 4, true); }
  string() { const len = this.u32(); this.at += len; return new TextDecoder().decode(this.bytes.subarray(this.at - len, this.at)); }
  list(item) { return Array.from({ length: this.u32() }, () => item(this)); }
  rect() { return { x0: this.f32(), y0: this.f32(), x1: this.f32(), y1: this.f32() }; }
  target() {
    const kind = this.u8();
    if (kind === 1) {
      const page = this.u32(), x = this.f32(), y = this.f32(), fit = FITS[this.u8()], a = this.f32(), b = this.f32();
      return {
        kind: "page", page, x: Number.isNaN(x) ? null : x, y: Number.isNaN(y) ? null : y, fit,
        ...(fit === "zoom" && { zoom: a }), ...(fit === "area" && { area: { x0: x, y0: y, x1: a, y1: b } }),
      };
    }
    if (kind === 2) return { kind: "uri", uri: this.string() };
    if (kind === 3) { const path = this.string(), page = this.u32(); return { kind: "file", path, page: page === 0xffffffff ? null : page }; }
    return null;
  }
  outlineItem() {
    const depth = this.u32(), flags = this.u8(), color = this.u32();
    return { title: this.string(), depth, open: !!(flags & 1), bold: !!(flags & 2), italic: !!(flags & 4), color, target: this.target() };
  }
  field() {
    const id = this.u32(), kind = KINDS[this.u8()], flags = this.u8(), area = this.rect(), limit = this.u32() || null;
    return {
      id, kind, area, limit, name: this.string(), label: this.string(), value: this.string(),
      options: this.list((r) => r.string()), picked: this.list((r) => r.u32()),
      on: !!(flags & 1), readOnly: !!(flags & 2), required: !!(flags & 4), multiline: !!(flags & 8), password: !!(flags & 16),
      several: !!(flags & 32), editable: !!(flags & 64),
    };
  }
}

const isNode = typeof process !== "undefined" && !!process.versions?.node;

/** Fonts of this computer by file name, for text whose font a file does not carry. Browsers have no such folder: pass `fonts` there. */
async function systemFonts() {
  const [fs, path, os] = await Promise.all(["node:fs", "node:path", "node:os"].map((name) => import(name)));
  let files;
  const list = () => {
    files = new Map();
    const home = os.homedir();
    for (const root of [
      "/System/Library/Fonts", "/Library/Fonts", "/usr/share/fonts", "/usr/local/share/fonts", "/run/current-system/sw/share/X11/fonts", "/system/fonts",
      path.join(process.env.WINDIR ?? "C:\\Windows", "Fonts"), path.join(home, "Library/Fonts"), path.join(home, ".local/share/fonts"), path.join(home, ".fonts"),
    ]) {
      let entries = [];
      try { entries = fs.readdirSync(root, { recursive: true, withFileTypes: true }); } catch { /* not on this system */ }
      for (const e of entries) if (!e.isDirectory() && !files.has(e.name.toLowerCase())) files.set(e.name.toLowerCase(), path.join(e.parentPath ?? e.path, e.name));
    }
  };
  return (names) => {
    if (!files) list();
    const file = names.map((name) => files.get(name.toLowerCase())).find(Boolean);
    return file ? fs.readFileSync(file) : null;
  };
}

/** Compiles the engine once. `wasm` is its bytes, a Response, a URL or a WebAssembly.Module; without it the file next to this one. */
export async function load(wasm) {
  if (wasm === undefined) wasm = (isNode && process.env.BLOOD_PDF_WASM) || new URL("./pdfrender.wasm", import.meta.url);
  if (isNode && (typeof wasm === "string" || (wasm instanceof URL && wasm.protocol === "file:"))) wasm = await (await import("node:fs/promises")).readFile(wasm);
  else if (typeof wasm === "string" || wasm instanceof URL) wasm = await fetch(wasm);
  if (typeof Response !== "undefined" && wasm instanceof Response) wasm = await wasm.arrayBuffer();
  const module = wasm instanceof WebAssembly.Module ? wasm : await WebAssembly.compile(wasm);
  const fonts = isNode ? await systemFonts() : () => null;
  return { open: (data, options) => new PdfDocument(module, data, { fonts, ...options }) };
}

/** Each document has an instance of its own, so a bug one file sets off cannot reach another. */
export class PdfDocument {
  #e; #data; #handle; #fonts;

  /** `fonts` gets the names of font files, best first, and answers the bytes of one or null. */
  constructor(module, data, { password = "", fonts = () => null } = {}) {
    this.#e = new WebAssembly.Instance(module, {}).exports;
    this.#e.__wasm_call_ctors?.();
    this.#fonts = fonts;
    this.#data = this.#copyIn(data instanceof Uint8Array ? data : new Uint8Array(data));
    const secret = this.#copyIn(new TextEncoder().encode(password)), handle = this.#take(8);
    this.pageCount = this.#check(this.#run(() => native.open(this.#e, this.#data, secret, handle)));
    this.#handle = new DataView(this.#e.memory.buffer).getBigUint64(handle.ptr, true);
    this.#give(secret, handle);
  }

  #take(bytes, len = bytes) {
    if (bytes === 0) return EMPTY;
    const ptr = this.#e.blood_alloc(bytes, 16) >>> 0;
    if (!ptr) throw new PdfError(-5);
    return { ptr, len, bytes };
  }
  #give(...slices) { for (const s of slices) if (s.ptr) this.#e.blood_free(s.ptr, s.bytes); }
  #copyIn(bytes) {
    const slice = this.#take(bytes.length);
    if (slice.ptr) new Uint8Array(this.#e.memory.buffer).set(bytes, slice.ptr);
    return slice;
  }
  /** A copy, since memory moves when it grows. */
  #copyOut(slice) { return new Uint8Array(this.#e.memory.buffer).slice(slice.ptr, slice.ptr + (slice.bytes ?? 0)); }

  /** A bug in the engine stops the instance for good, so the document closes. */
  #run(call) {
    if (!this.#e) throw new PdfError(-7);
    try { return call(); } catch (cause) {
      if (!(cause instanceof WebAssembly.RuntimeError)) throw cause;
      this.#e = null;
      throw new PdfError(-100, { cause });
    }
  }
  #check(code) { if (code < 0) throw new PdfError(code); return code; }

  #supplyFont() {
    const names = this.#take(1024), slot = this.#check(native.fontWanted(this.#e, this.#handle, this.#data));
    const size = this.#check(native.fontFiles(this.#e, slot, names));
    const font = this.#copyIn(this.#fonts(new TextDecoder().decode(this.#copyOut(names).subarray(0, size)).split("|")) ?? new Uint8Array(0));
    this.#check(native.addFont(this.#e, this.#handle, this.#data, slot, font));
    this.#give(names, font);
  }
  /** Calls again for each font the page turns out to need. */
  #call(name, ...args) {
    return this.#run(() => {
      let code;
      while ((code = native[name](this.#e, this.#handle, this.#data, ...args)) === FONT_WANTED) this.#supplyFont();
      return this.#check(code);
    });
  }
  /** Runs `call` with room for each of `sizes`, [bytes, elements], and answers what was put there. */
  #filled(sizes, call) {
    if (!this.#e) throw new PdfError(-7);
    const slices = sizes.map(([bytes, len]) => this.#take(bytes, len));
    try { call(...slices); return slices.map((s) => this.#copyOut(s)); } finally { if (this.#e) this.#give(...slices); }
  }
  #kept(name, ...args) {
    const [bytes] = this.#filled([[this.#call(name, ...args)]], (out) => this.#call("copy", out));
    return bytes;
  }

  /** Frees the document's memory now instead of when it is collected. */
  close() { this.#e = null; }

  /** Width and height in points. */
  pageSize(page) {
    const [bytes] = this.#filled([[16, 2]], (size) => this.#call("pageSize", page, size));
    const [width, height] = new Float64Array(bytes.buffer);
    return { width, height };
  }
  pagePixels(page, scale = 1) {
    const { width, height } = this.pageSize(page), pixels = (points) => Math.max(1, Math.floor(points * scale + 0.999999));
    return { width: pixels(width), height: pixels(height) };
  }
  /** Draws a page on white, or only the pixels `tile` ({ x, y, width, height }) of it. `data` is premultiplied RGBA and fits `new ImageData(...)`. */
  render(page, { scale = 1, tile } = {}) {
    const { x = 0, y = 0, width, height } = tile ?? this.pagePixels(page, scale);
    const [bytes] = this.#filled([[width * height * 4]], (out) => this.#call("render", page, scale, x, y, width, height, out));
    return { width, height, data: new Uint8ClampedArray(bytes.buffer) };
  }
  /** The text, and what each character reads as with its box. Spaces and line ends that the page only leaves room for have an empty box. */
  text(page) {
    const [size] = this.#filled([[16, 2]], (out) => this.#call("text", page, out));
    const [bytes, count] = Array.from(new BigUint64Array(size.buffer), Number);
    const [text, offsets, boxes] = this.#filled([[bytes], [count * 4, count], [count * 16, count * 4]], (...out) => this.#call("textCopy", ...out));
    const starts = [...new Uint32Array(offsets.buffer), bytes], at = new Float32Array(boxes.buffer), decoder = new TextDecoder("utf-8", { ignoreBOM: true });
    const chars = Array.from({ length: count }, (_, i) => ({
      text: decoder.decode(text.subarray(starts[i], starts[i + 1])), box: { x0: at[i * 4], y0: at[i * 4 + 1], x1: at[i * 4 + 2], y1: at[i * 4 + 3] },
    }));
    return { text: decoder.decode(text), chars };
  }
  /** Pages `first` up to `last`, which is left out, as "text", "markdown" or "html". */
  export({ first = 0, last = this.pageCount, format = "markdown" } = {}) {
    return new TextDecoder().decode(this.#kept("exportPages", first, last, FORMATS.indexOf(format)));
  }
  layers() { return new Reader(this.#kept("layers")).list((r) => ({ shown: r.u8() === 1, name: r.string() })); }
  /** Shows or hides the layer at that place in `layers`, from now on. */
  showLayer(index, shown) { this.#call("showLayer", index, shown ? 1 : 0); }
  /** Turns every page clockwise by quarter turns, on top of those before. Sizes, text, links and fields turn along. */
  turnView(quarters) { this.#call("turnView", quarters); }
  /** Puts pixels that `render` drew on paper of another color, with `ink` for black, both 0xRRGGBB. */
  recolor(bitmap, paper, ink) {
    if (!this.#e) throw new PdfError(-7);
    const pixels = this.#copyIn(bitmap.data);
    this.#run(() => this.#check(native.recolor(this.#e, pixels, paper, ink)));
    bitmap.data.set(this.#copyOut(pixels));
    this.#give(pixels);
  }
  /** Check an address before you open it: it may have any scheme. */
  links(page) { return new Reader(this.#kept("links", page)).list((r) => ({ areas: r.list((r) => r.rect()), target: r.target() })); }
  outline() { return new Reader(this.#kept("outline")).list((r) => r.outlineItem()); }
  /** The label of every page; empty when the document does not number its pages itself. */
  pageLabels() { return new Reader(this.#kept("pageLabels")).list((r) => r.string()); }
  info() {
    const r = new Reader(this.#kept("info"));
    return Object.fromEntries(["title", "author", "subject", "keywords", "creator", "producer", "created", "modified"].map((name) => [name, r.string()]));
  }
  fields(page) { return new Reader(this.#kept("fields", page)).list((r) => r.field()); }
  /** Fills in a field that `fields` answered: text, true or false for a box or radio button, or an array of rows for a list. */
  setField(field, value) {
    if (typeof value === "boolean") { this.#call("setOn", field.id, value ? 1 : 0); return; }
    if (!this.#e) throw new PdfError(-7);
    const text = typeof value === "string";
    const slice = this.#copyIn(text ? new TextEncoder().encode(value) : new Uint8Array(Uint32Array.from(value).buffer));
    if (!text) slice.len = value.length;
    try { this.#call(text ? "setText" : "setPicked", field.id, slice); } finally { if (this.#e) this.#give(slice); }
  }
  /** The bytes of the file with what was filled in. */
  save() { return this.#kept("save"); }
}
