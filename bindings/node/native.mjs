// Written by bindings/generate.py from the C header. Do not edit.
// `e` is the exports of a WebAssembly instance; a slice is { ptr, len } in its memory.

export const addAnnotation = (e, handle, data, index, record) => Number(e.pdfr_add_annotation(BigInt(handle), data.ptr, data.len, BigInt(index), record.ptr, record.len));
export const addFont = (e, handle, data, slot, font) => Number(e.pdfr_add_font(BigInt(handle), data.ptr, data.len, BigInt(slot), font.ptr, font.len));
export const annotations = (e, handle, data, index) => Number(e.pdfr_annotations(BigInt(handle), data.ptr, data.len, BigInt(index)));
export const canUndo = (e, handle, data) => Number(e.pdfr_can_undo(BigInt(handle), data.ptr, data.len));
export const changeAnnotation = (e, handle, data, record) => Number(e.pdfr_change_annotation(BigInt(handle), data.ptr, data.len, record.ptr, record.len));
export const close = (e, handle) => Number(e.pdfr_close(BigInt(handle)));
export const copy = (e, handle, data, out) => Number(e.pdfr_copy(BigInt(handle), data.ptr, data.len, out.ptr, out.len));
export const deleteAnnotation = (e, handle, data, id) => Number(e.pdfr_delete_annotation(BigInt(handle), data.ptr, data.len, BigInt(id)));
export const exportPages = (e, handle, data, from_value, to, format) => Number(e.pdfr_export(BigInt(handle), data.ptr, data.len, BigInt(from_value), BigInt(to), format));
export const fields = (e, handle, data, index) => Number(e.pdfr_fields(BigInt(handle), data.ptr, data.len, BigInt(index)));
export const fontFiles = (e, slot, out) => Number(e.pdfr_font_files(BigInt(slot), out.ptr, out.len));
export const fontWanted = (e, handle, data) => Number(e.pdfr_font_wanted(BigInt(handle), data.ptr, data.len));
export const info = (e, handle, data) => Number(e.pdfr_info(BigInt(handle), data.ptr, data.len));
export const layers = (e, handle, data) => Number(e.pdfr_layers(BigInt(handle), data.ptr, data.len));
export const links = (e, handle, data, index) => Number(e.pdfr_links(BigInt(handle), data.ptr, data.len, BigInt(index)));
export const open = (e, data, password, handle) => Number(e.pdfr_open(data.ptr, data.len, password.ptr, password.len, handle.ptr));
export const opening = (e, handle, data) => Number(e.pdfr_opening(BigInt(handle), data.ptr, data.len));
export const outline = (e, handle, data) => Number(e.pdfr_outline(BigInt(handle), data.ptr, data.len));
export const pageLabels = (e, handle, data) => Number(e.pdfr_page_labels(BigInt(handle), data.ptr, data.len));
export const pageSize = (e, handle, data, index, size) => Number(e.pdfr_page_size(BigInt(handle), data.ptr, data.len, BigInt(index), size.ptr, size.len));
export const permissions = (e, handle, data) => Number(e.pdfr_permissions(BigInt(handle), data.ptr, data.len));
export const printCopy = (e, handle, data) => Number(e.pdfr_print_copy(BigInt(handle), data.ptr, data.len));
export const recolor = (e, pixels, paper, ink) => Number(e.pdfr_recolor(pixels.ptr, pixels.len, paper, ink));
export const render = (e, handle, data, index, scale, x, y, w, h, out) => Number(e.pdfr_render(BigInt(handle), data.ptr, data.len, BigInt(index), scale, x, y, w, h, out.ptr, out.len));
export const save = (e, handle, data) => Number(e.pdfr_save(BigInt(handle), data.ptr, data.len));
export const setOn = (e, handle, data, id, on) => Number(e.pdfr_set_on(BigInt(handle), data.ptr, data.len, BigInt(id), on));
export const setPicked = (e, handle, data, id, rows) => Number(e.pdfr_set_picked(BigInt(handle), data.ptr, data.len, BigInt(id), rows.ptr, rows.len));
export const setText = (e, handle, data, id, text) => Number(e.pdfr_set_text(BigInt(handle), data.ptr, data.len, BigInt(id), text.ptr, text.len));
export const showLayer = (e, handle, data, i, shown) => Number(e.pdfr_show_layer(BigInt(handle), data.ptr, data.len, BigInt(i), shown));
export const structure = (e, handle, data, index) => Number(e.pdfr_structure(BigInt(handle), data.ptr, data.len, BigInt(index)));
export const text = (e, handle, data, index, size) => Number(e.pdfr_text(BigInt(handle), data.ptr, data.len, BigInt(index), size.ptr, size.len));
export const textCopy = (e, handle, data, text, offsets, boxes) => Number(e.pdfr_text_copy(BigInt(handle), data.ptr, data.len, text.ptr, text.len, offsets.ptr, offsets.len, boxes.ptr, boxes.len));
export const turnView = (e, handle, data, quarters) => Number(e.pdfr_turn_view(BigInt(handle), data.ptr, data.len, quarters));
export const undoAnnotation = (e, handle, data, redo) => Number(e.pdfr_undo_annotation(BigInt(handle), data.ptr, data.len, redo));
