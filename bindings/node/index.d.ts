export interface Rect { x0: number; y0: number; x1: number; y1: number }
export type Fit = "keep" | "zoom" | "page" | "width" | "height" | "area";
export type Target =
  | { kind: "page"; page: number; x: number | null; y: number | null; fit: Fit; zoom?: number; area?: Rect }
  | { kind: "uri"; uri: string }
  | { kind: "file"; path: string; page: number | null }
  | null;
export interface Link { areas: Rect[]; target: Target }
export interface OutlineItem { title: string; depth: number; open: boolean; bold: boolean; italic: boolean; color: number; target: Target }
export interface Info { title: string; author: string; subject: string; keywords: string; creator: string; producer: string; created: string; modified: string }
export interface Field {
  /** 0 when the field cannot be changed. */
  id: number;
  kind: "text" | "check" | "radio" | "button" | "list" | "combo" | "signature";
  area: Rect; limit: number | null; name: string; label: string; value: string; options: string[]; picked: number[];
  on: boolean; readOnly: boolean; required: boolean; multiline: boolean; password: boolean; several: boolean; editable: boolean;
}
export interface Bitmap { width: number; height: number; data: Uint8ClampedArray<ArrayBuffer> }
export interface PageText { text: string; chars: { text: string; box: Rect }[] }
export interface OpenOptions {
  password?: string;
  /** Finds a font that the file does not carry: gets the names of font files, best first. */
  fonts?: (names: string[]) => Uint8Array | null;
}
export declare class PdfError extends Error { code: number; get passwordNeeded(): boolean }
export declare class PdfDocument {
  constructor(module: WebAssembly.Module, data: Uint8Array | ArrayBuffer, options?: OpenOptions);
  readonly pageCount: number;
  close(): void;
  pageSize(page: number): { width: number; height: number };
  pagePixels(page: number, scale?: number): { width: number; height: number };
  render(page: number, options?: { scale?: number; tile?: { x: number; y: number; width: number; height: number } }): Bitmap;
  text(page: number): PageText;
  export(options?: { first?: number; last?: number; format?: "text" | "markdown" | "html" }): string;
  layers(): { shown: boolean; name: string }[];
  showLayer(index: number, shown: boolean): void;
  turnView(quarters: number): void;
  recolor(bitmap: Bitmap, paper: number, ink: number): void;
  attachments(): { name: string; description: string; type: string; created: string; modified: string; size: number; page: number | null }[];
  attachment(index: number): Uint8Array;
  links(page: number): Link[];
  outline(): OutlineItem[];
  pageLabels(): string[];
  info(): Info;
  fields(page: number): Field[];
  setField(field: Field, value: string | boolean | number[]): void;
  start(now?: Date): void;
  press(field: Field): void;
  reset(): void;
  takeRequests(): Request[];
  submission(request: Request): Uint8Array;
  save(): Uint8Array;
}
/** What a form asks for. Ask the reader before opening, printing or sending anything. */
export interface Request {
  kind: "alert" | "beep" | "page" | "print" | "open" | "submit" | "focus";
  text: string; page: number; format: string; fields: string[]; empty: boolean;
}
export declare class NewFile {
  constructor(module: WebAssembly.Module);
  add(data: Uint8Array | ArrayBuffer, options?: { password?: string; pages?: number[]; turn?: number }): void;
  addBlank(width?: number, height?: number): void;
  attach(name: string, body: Uint8Array, options?: { type?: string; description?: string }): void;
  setDetail(name: keyof Info, text: string): void;
  unlock(): void;
  makeSmaller(options?: { dotsPerInch?: number; quality?: number }): void;
  save(): Uint8Array;
}
export declare function load(wasm?: BufferSource | Response | URL | string | WebAssembly.Module): Promise<{ open(data: Uint8Array | ArrayBuffer, options?: OpenOptions): PdfDocument; newFile(): NewFile }>;
