"""Written by bindings/generate.py from the C header. Do not edit."""
from ctypes import c_double, c_float, c_int32, c_int64, c_size_t, c_uint32, c_uint64, c_void_p

TRAPPED = -100

SIGNATURES = {
    "add_annotation": [c_uint64, c_void_p, c_size_t, c_uint64, c_void_p, c_size_t],
    "add_font": [c_uint64, c_void_p, c_size_t, c_uint64, c_void_p, c_size_t],
    "add_picture": [c_uint64, c_void_p, c_size_t, c_uint64, c_void_p, c_size_t, c_uint64, c_uint64, c_void_p, c_size_t],
    "annotations": [c_uint64, c_void_p, c_size_t, c_uint64],
    "attachment": [c_uint64, c_void_p, c_size_t, c_uint64],
    "attachments": [c_uint64, c_void_p, c_size_t],
    "can_undo": [c_uint64, c_void_p, c_size_t],
    "change_annotation": [c_uint64, c_void_p, c_size_t, c_void_p, c_size_t],
    "change_line": [c_uint64, c_void_p, c_size_t, c_uint64, c_uint64, c_void_p, c_size_t, c_void_p, c_size_t],
    "change_picture": [c_uint64, c_void_p, c_size_t, c_uint64, c_uint64, c_void_p, c_size_t, c_uint64, c_uint64, c_void_p, c_size_t],
    "close": [c_uint64],
    "copy": [c_uint64, c_void_p, c_size_t, c_void_p, c_size_t],
    "delete_annotation": [c_uint64, c_void_p, c_size_t, c_uint64],
    "edit_attach": [c_uint64, c_void_p, c_size_t, c_void_p, c_size_t, c_void_p, c_size_t, c_void_p, c_size_t],
    "edit_blank": [c_uint64, c_double, c_double],
    "edit_close": [c_uint64],
    "edit_copy": [c_uint64, c_void_p, c_size_t],
    "edit_detail": [c_uint64, c_uint32, c_void_p, c_size_t],
    "edit_finish": [c_uint64],
    "edit_leave_out": [c_uint64, c_uint64],
    "edit_lock": [c_uint64, c_void_p, c_size_t, c_void_p, c_size_t, c_uint32, c_void_p, c_size_t],
    "edit_new": [c_void_p],
    "edit_object": [c_uint64, c_void_p, c_size_t, c_void_p, c_size_t, c_void_p, c_size_t],
    "edit_order": [c_uint64, c_void_p, c_size_t],
    "edit_outline": [c_uint64, c_void_p, c_size_t],
    "edit_put_on": [c_uint64, c_uint64, c_uint32, c_void_p, c_size_t, c_void_p, c_size_t],
    "edit_smaller": [c_uint64, c_double, c_uint32],
    "edit_take": [c_uint64, c_uint64, c_void_p, c_size_t, c_void_p, c_size_t],
    "edit_unlock": [c_uint64],
    "export": [c_uint64, c_void_p, c_size_t, c_uint64, c_uint64, c_uint32],
    "fields": [c_uint64, c_void_p, c_size_t, c_uint64],
    "flow_line": [c_uint64, c_void_p, c_size_t, c_uint64, c_uint64, c_void_p, c_size_t, c_void_p, c_size_t],
    "font_files": [c_uint64, c_void_p, c_size_t],
    "font_wanted": [c_uint64, c_void_p, c_size_t],
    "fonts": [c_uint64, c_void_p, c_size_t, c_uint64],
    "info": [c_uint64, c_void_p, c_size_t],
    "layers": [c_uint64, c_void_p, c_size_t],
    "lines": [c_uint64, c_void_p, c_size_t, c_uint64],
    "links": [c_uint64, c_void_p, c_size_t, c_uint64],
    "open": [c_void_p, c_size_t, c_void_p, c_size_t, c_void_p],
    "opening": [c_uint64, c_void_p, c_size_t],
    "outline": [c_uint64, c_void_p, c_size_t],
    "page_labels": [c_uint64, c_void_p, c_size_t],
    "page_size": [c_uint64, c_void_p, c_size_t, c_uint64, c_void_p, c_size_t],
    "page_time": [c_uint64, c_void_p, c_size_t, c_uint64],
    "permissions": [c_uint64, c_void_p, c_size_t],
    "pictures": [c_uint64, c_void_p, c_size_t, c_uint64],
    "press": [c_uint64, c_void_p, c_size_t, c_uint64],
    "print_copy": [c_uint64, c_void_p, c_size_t],
    "recolor": [c_void_p, c_size_t, c_uint32, c_uint32],
    "redact": [c_uint64, c_void_p, c_size_t, c_uint64, c_void_p, c_size_t, c_int64],
    "render": [c_uint64, c_void_p, c_size_t, c_uint64, c_double, c_uint32, c_uint32, c_uint32, c_uint32, c_void_p, c_size_t],
    "requests": [c_uint64, c_void_p, c_size_t],
    "reset": [c_uint64, c_void_p, c_size_t],
    "save": [c_uint64, c_void_p, c_size_t],
    "scales": [c_uint64, c_void_p, c_size_t, c_uint64],
    "set_on": [c_uint64, c_void_p, c_size_t, c_uint64, c_uint32],
    "set_picked": [c_uint64, c_void_p, c_size_t, c_uint64, c_void_p, c_size_t],
    "set_text": [c_uint64, c_void_p, c_size_t, c_uint64, c_void_p, c_size_t],
    "show_layer": [c_uint64, c_void_p, c_size_t, c_uint64, c_uint32],
    "start": [c_uint64, c_void_p, c_size_t, c_double],
    "structure": [c_uint64, c_void_p, c_size_t, c_uint64],
    "submission": [c_uint64, c_void_p, c_size_t, c_uint32, c_void_p, c_size_t, c_uint32],
    "text": [c_uint64, c_void_p, c_size_t, c_uint64, c_void_p, c_size_t],
    "text_copy": [c_uint64, c_void_p, c_size_t, c_void_p, c_size_t, c_void_p, c_size_t, c_void_p, c_size_t],
    "turn_view": [c_uint64, c_void_p, c_size_t, c_int32],
    "undo_annotation": [c_uint64, c_void_p, c_size_t, c_uint32],
}


class Native:
    """The functions of `lib`. Slices are bytes or ctypes arrays."""

    def __init__(self, lib):
        self.lib = lib
        for name, types in SIGNATURES.items():
            function = getattr(lib, "pdfr_" + name)
            function.argtypes, function.restype = types, c_int64

    def checked(self, code):
        return TRAPPED if code == 0 and self.lib.blood_last_trap_code() else code

    def add_annotation(self, handle, data, index, record):
        return self.checked(self.lib.pdfr_add_annotation(handle, data, len(data), index, record, len(record)))

    def add_font(self, handle, data, slot, font):
        return self.checked(self.lib.pdfr_add_font(handle, data, len(data), slot, font, len(font)))

    def add_picture(self, handle, data, index, record, width, height, pixels):
        return self.checked(self.lib.pdfr_add_picture(handle, data, len(data), index, record, len(record), width, height, pixels, len(pixels)))

    def annotations(self, handle, data, index):
        return self.checked(self.lib.pdfr_annotations(handle, data, len(data), index))

    def attachment(self, handle, data, index):
        return self.checked(self.lib.pdfr_attachment(handle, data, len(data), index))

    def attachments(self, handle, data):
        return self.checked(self.lib.pdfr_attachments(handle, data, len(data)))

    def can_undo(self, handle, data):
        return self.checked(self.lib.pdfr_can_undo(handle, data, len(data)))

    def change_annotation(self, handle, data, record):
        return self.checked(self.lib.pdfr_change_annotation(handle, data, len(data), record, len(record)))

    def change_line(self, handle, data, index, line, was, text):
        return self.checked(self.lib.pdfr_change_line(handle, data, len(data), index, line, was, len(was), text, len(text)))

    def change_picture(self, handle, data, index, number, areas, w, h, bytes):
        return self.checked(self.lib.pdfr_change_picture(handle, data, len(data), index, number, areas, len(areas), w, h, bytes, len(bytes)))

    def close(self, handle):
        return self.checked(self.lib.pdfr_close(handle))

    def copy(self, handle, data, out):
        return self.checked(self.lib.pdfr_copy(handle, data, len(data), out, len(out)))

    def delete_annotation(self, handle, data, id):
        return self.checked(self.lib.pdfr_delete_annotation(handle, data, len(data), id))

    def edit_attach(self, handle, name, mime, description, body):
        return self.checked(self.lib.pdfr_edit_attach(handle, name, len(name), mime, len(mime), description, len(description), body, len(body)))

    def edit_blank(self, handle, width, height):
        return self.checked(self.lib.pdfr_edit_blank(handle, width, height))

    def edit_close(self, handle):
        return self.checked(self.lib.pdfr_edit_close(handle))

    def edit_copy(self, handle, out):
        return self.checked(self.lib.pdfr_edit_copy(handle, out, len(out)))

    def edit_detail(self, handle, which, text):
        return self.checked(self.lib.pdfr_edit_detail(handle, which, text, len(text)))

    def edit_finish(self, handle):
        return self.checked(self.lib.pdfr_edit_finish(handle))

    def edit_leave_out(self, handle, index):
        return self.checked(self.lib.pdfr_edit_leave_out(handle, index))

    def edit_lock(self, handle, user, owner, rights, random):
        return self.checked(self.lib.pdfr_edit_lock(handle, user, len(user), owner, len(owner), rights, random, len(random)))

    def edit_new(self, handle):
        return self.checked(self.lib.pdfr_edit_new(handle))

    def edit_object(self, handle, text, body, keep):
        return self.checked(self.lib.pdfr_edit_object(handle, text, len(text), body, len(body), keep, len(keep)))

    def edit_order(self, handle, order):
        return self.checked(self.lib.pdfr_edit_order(handle, order, len(order)))

    def edit_outline(self, handle, record):
        return self.checked(self.lib.pdfr_edit_outline(handle, record, len(record)))

    def edit_put_on(self, handle, index, flags, body, resources):
        return self.checked(self.lib.pdfr_edit_put_on(handle, index, flags, body, len(body), resources, len(resources)))

    def edit_smaller(self, handle, dots, quality):
        return self.checked(self.lib.pdfr_edit_smaller(handle, dots, quality))

    def edit_take(self, handle, doc, data, picks):
        return self.checked(self.lib.pdfr_edit_take(handle, doc, data, len(data), picks, len(picks)))

    def edit_unlock(self, handle):
        return self.checked(self.lib.pdfr_edit_unlock(handle))

    def export(self, handle, data, from_value, to, format):
        return self.checked(self.lib.pdfr_export(handle, data, len(data), from_value, to, format))

    def fields(self, handle, data, index):
        return self.checked(self.lib.pdfr_fields(handle, data, len(data), index))

    def flow_line(self, handle, data, index, line, was, text):
        return self.checked(self.lib.pdfr_flow_line(handle, data, len(data), index, line, was, len(was), text, len(text)))

    def font_files(self, slot, out):
        return self.checked(self.lib.pdfr_font_files(slot, out, len(out)))

    def font_wanted(self, handle, data):
        return self.checked(self.lib.pdfr_font_wanted(handle, data, len(data)))

    def fonts(self, handle, data, index):
        return self.checked(self.lib.pdfr_fonts(handle, data, len(data), index))

    def info(self, handle, data):
        return self.checked(self.lib.pdfr_info(handle, data, len(data)))

    def layers(self, handle, data):
        return self.checked(self.lib.pdfr_layers(handle, data, len(data)))

    def lines(self, handle, data, index):
        return self.checked(self.lib.pdfr_lines(handle, data, len(data), index))

    def links(self, handle, data, index):
        return self.checked(self.lib.pdfr_links(handle, data, len(data), index))

    def open(self, data, password, handle):
        return self.checked(self.lib.pdfr_open(data, len(data), password, len(password), handle))

    def opening(self, handle, data):
        return self.checked(self.lib.pdfr_opening(handle, data, len(data)))

    def outline(self, handle, data):
        return self.checked(self.lib.pdfr_outline(handle, data, len(data)))

    def page_labels(self, handle, data):
        return self.checked(self.lib.pdfr_page_labels(handle, data, len(data)))

    def page_size(self, handle, data, index, size):
        return self.checked(self.lib.pdfr_page_size(handle, data, len(data), index, size, len(size)))

    def page_time(self, handle, data, index):
        return self.checked(self.lib.pdfr_page_time(handle, data, len(data), index))

    def permissions(self, handle, data):
        return self.checked(self.lib.pdfr_permissions(handle, data, len(data)))

    def pictures(self, handle, data, index):
        return self.checked(self.lib.pdfr_pictures(handle, data, len(data), index))

    def press(self, handle, data, id):
        return self.checked(self.lib.pdfr_press(handle, data, len(data), id))

    def print_copy(self, handle, data):
        return self.checked(self.lib.pdfr_print_copy(handle, data, len(data)))

    def recolor(self, pixels, paper, ink):
        return self.checked(self.lib.pdfr_recolor(pixels, len(pixels), paper, ink))

    def redact(self, handle, data, index, areas, color):
        return self.checked(self.lib.pdfr_redact(handle, data, len(data), index, areas, len(areas), color))

    def render(self, handle, data, index, scale, x, y, w, h, out):
        return self.checked(self.lib.pdfr_render(handle, data, len(data), index, scale, x, y, w, h, out, len(out)))

    def requests(self, handle, data):
        return self.checked(self.lib.pdfr_requests(handle, data, len(data)))

    def reset(self, handle, data):
        return self.checked(self.lib.pdfr_reset(handle, data, len(data)))

    def save(self, handle, data):
        return self.checked(self.lib.pdfr_save(handle, data, len(data)))

    def scales(self, handle, data, index):
        return self.checked(self.lib.pdfr_scales(handle, data, len(data), index))

    def set_on(self, handle, data, id, on):
        return self.checked(self.lib.pdfr_set_on(handle, data, len(data), id, on))

    def set_picked(self, handle, data, id, rows):
        return self.checked(self.lib.pdfr_set_picked(handle, data, len(data), id, rows, len(rows)))

    def set_text(self, handle, data, id, text):
        return self.checked(self.lib.pdfr_set_text(handle, data, len(data), id, text, len(text)))

    def show_layer(self, handle, data, i, shown):
        return self.checked(self.lib.pdfr_show_layer(handle, data, len(data), i, shown))

    def start(self, handle, data, now):
        return self.checked(self.lib.pdfr_start(handle, data, len(data), now))

    def structure(self, handle, data, index):
        return self.checked(self.lib.pdfr_structure(handle, data, len(data), index))

    def submission(self, handle, data, format, names, empty):
        return self.checked(self.lib.pdfr_submission(handle, data, len(data), format, names, len(names), empty))

    def text(self, handle, data, index, size):
        return self.checked(self.lib.pdfr_text(handle, data, len(data), index, size, len(size)))

    def text_copy(self, handle, data, text, offsets, boxes):
        return self.checked(self.lib.pdfr_text_copy(handle, data, len(data), text, len(text), offsets, len(offsets), boxes, len(boxes)))

    def turn_view(self, handle, data, quarters):
        return self.checked(self.lib.pdfr_turn_view(handle, data, len(data), quarters))

    def undo_annotation(self, handle, data, redo):
        return self.checked(self.lib.pdfr_undo_annotation(handle, data, len(data), redo))
