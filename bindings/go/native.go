// Written by bindings/generate.py from the C header. Do not edit.

package bloodpdf

// #include "pdfr.h"
import "C"
import (
	"runtime"
	"unsafe"
)

const trapped = -100

// native runs one call on a thread the engine knows, and turns a trap into its own code.
func native(call func() C.int64_t) int64 {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	C.blood_thread_enter()
	code := int64(call())
	if code == 0 && C.blood_last_trap_code() != 0 {
		return trapped
	}
	return code
}

func nativeAddAnnotation(handle uint64, data []byte, index uint64, record []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_add_annotation(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), (*C.uint8_t)(unsafe.SliceData(record)), C.size_t(len(record)))
	})
}

func nativeAddFont(handle uint64, data []byte, slot uint64, font []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_add_font(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(slot), (*C.uint8_t)(unsafe.SliceData(font)), C.size_t(len(font)))
	})
}

func nativeAddPicture(handle uint64, data []byte, index uint64, record []byte, width uint64, height uint64, pixels []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_add_picture(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), (*C.uint8_t)(unsafe.SliceData(record)), C.size_t(len(record)), C.uint64_t(width), C.uint64_t(height), (*C.uint8_t)(unsafe.SliceData(pixels)), C.size_t(len(pixels)))
	})
}

func nativeAnnotations(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_annotations(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativeAttachment(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_attachment(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativeAttachments(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_attachments(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeCanUndo(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_can_undo(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeChangeAnnotation(handle uint64, data []byte, record []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_change_annotation(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), (*C.uint8_t)(unsafe.SliceData(record)), C.size_t(len(record)))
	})
}

func nativeChangeLine(handle uint64, data []byte, index uint64, line uint64, was []byte, text []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_change_line(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), C.uint64_t(line), (*C.uint8_t)(unsafe.SliceData(was)), C.size_t(len(was)), (*C.uint8_t)(unsafe.SliceData(text)), C.size_t(len(text)))
	})
}

func nativeChangePicture(handle uint64, data []byte, index uint64, number uint64, areas []float64, w uint64, h uint64, bytes []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_change_picture(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), C.uint64_t(number), (*C.double)(unsafe.SliceData(areas)), C.size_t(len(areas)), C.uint64_t(w), C.uint64_t(h), (*C.uint8_t)(unsafe.SliceData(bytes)), C.size_t(len(bytes)))
	})
}

func nativeClose(handle uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_close(C.uint64_t(handle))
	})
}

func nativeCopy(handle uint64, data []byte, out []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_copy(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), (*C.uint8_t)(unsafe.SliceData(out)), C.size_t(len(out)))
	})
}

func nativeDeleteAnnotation(handle uint64, data []byte, id uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_delete_annotation(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(id))
	})
}

func nativeEditAttach(handle uint64, name []byte, mime []byte, description []byte, body []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_attach(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(name)), C.size_t(len(name)), (*C.uint8_t)(unsafe.SliceData(mime)), C.size_t(len(mime)), (*C.uint8_t)(unsafe.SliceData(description)), C.size_t(len(description)), (*C.uint8_t)(unsafe.SliceData(body)), C.size_t(len(body)))
	})
}

func nativeEditBlank(handle uint64, width float64, height float64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_blank(C.uint64_t(handle), C.double(width), C.double(height))
	})
}

func nativeEditClose(handle uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_close(C.uint64_t(handle))
	})
}

func nativeEditCopy(handle uint64, out []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_copy(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(out)), C.size_t(len(out)))
	})
}

func nativeEditDetail(handle uint64, which uint32, text []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_detail(C.uint64_t(handle), C.uint32_t(which), (*C.uint8_t)(unsafe.SliceData(text)), C.size_t(len(text)))
	})
}

func nativeEditFinish(handle uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_finish(C.uint64_t(handle))
	})
}

func nativeEditLeaveOut(handle uint64, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_leave_out(C.uint64_t(handle), C.uint64_t(index))
	})
}

func nativeEditLock(handle uint64, user []byte, owner []byte, rights uint32, random []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_lock(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(user)), C.size_t(len(user)), (*C.uint8_t)(unsafe.SliceData(owner)), C.size_t(len(owner)), C.uint32_t(rights), (*C.uint8_t)(unsafe.SliceData(random)), C.size_t(len(random)))
	})
}

func nativeEditNew(handle *uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_new((*C.uint64_t)(handle))
	})
}

func nativeEditObject(handle uint64, text []byte, body []byte, keep []uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_object(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(text)), C.size_t(len(text)), (*C.uint8_t)(unsafe.SliceData(body)), C.size_t(len(body)), (*C.uint32_t)(unsafe.SliceData(keep)), C.size_t(len(keep)))
	})
}

func nativeEditOrder(handle uint64, order []uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_order(C.uint64_t(handle), (*C.uint32_t)(unsafe.SliceData(order)), C.size_t(len(order)))
	})
}

func nativeEditOutline(handle uint64, record []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_outline(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(record)), C.size_t(len(record)))
	})
}

func nativeEditPutOn(handle uint64, index uint64, flags uint32, body []byte, resources []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_put_on(C.uint64_t(handle), C.uint64_t(index), C.uint32_t(flags), (*C.uint8_t)(unsafe.SliceData(body)), C.size_t(len(body)), (*C.uint8_t)(unsafe.SliceData(resources)), C.size_t(len(resources)))
	})
}

func nativeEditSmaller(handle uint64, dots float64, quality uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_smaller(C.uint64_t(handle), C.double(dots), C.uint32_t(quality))
	})
}

func nativeEditTake(handle uint64, doc uint64, data []byte, picks []uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_take(C.uint64_t(handle), C.uint64_t(doc), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), (*C.uint32_t)(unsafe.SliceData(picks)), C.size_t(len(picks)))
	})
}

func nativeEditUnlock(handle uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_edit_unlock(C.uint64_t(handle))
	})
}

func nativeExport(handle uint64, data []byte, fromValue uint64, to uint64, format uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_export(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(fromValue), C.uint64_t(to), C.uint32_t(format))
	})
}

func nativeFields(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_fields(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativeFlowLine(handle uint64, data []byte, index uint64, line uint64, was []byte, text []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_flow_line(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), C.uint64_t(line), (*C.uint8_t)(unsafe.SliceData(was)), C.size_t(len(was)), (*C.uint8_t)(unsafe.SliceData(text)), C.size_t(len(text)))
	})
}

func nativeFontFiles(slot uint64, out []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_font_files(C.uint64_t(slot), (*C.uint8_t)(unsafe.SliceData(out)), C.size_t(len(out)))
	})
}

func nativeFontWanted(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_font_wanted(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeFonts(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_fonts(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativeInfo(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_info(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeLayers(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_layers(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeLines(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_lines(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativeLinks(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_links(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativeOpen(data []byte, password []byte, handle *uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_open((*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), (*C.uint8_t)(unsafe.SliceData(password)), C.size_t(len(password)), (*C.uint64_t)(handle))
	})
}

func nativeOpening(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_opening(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeOutline(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_outline(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativePageLabels(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_page_labels(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativePageSize(handle uint64, data []byte, index uint64, size []float64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_page_size(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), (*C.double)(unsafe.SliceData(size)), C.size_t(len(size)))
	})
}

func nativePageTime(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_page_time(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativePermissions(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_permissions(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativePictures(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_pictures(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativePress(handle uint64, data []byte, id uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_press(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(id))
	})
}

func nativePrintCopy(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_print_copy(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeRecolor(pixels []byte, paper uint32, ink uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_recolor((*C.uint8_t)(unsafe.SliceData(pixels)), C.size_t(len(pixels)), C.uint32_t(paper), C.uint32_t(ink))
	})
}

func nativeRedact(handle uint64, data []byte, index uint64, areas []float64, color int64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_redact(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), (*C.double)(unsafe.SliceData(areas)), C.size_t(len(areas)), C.int64_t(color))
	})
}

func nativeRender(handle uint64, data []byte, index uint64, scale float64, x uint32, y uint32, w uint32, h uint32, out []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_render(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), C.double(scale), C.uint32_t(x), C.uint32_t(y), C.uint32_t(w), C.uint32_t(h), (*C.uint8_t)(unsafe.SliceData(out)), C.size_t(len(out)))
	})
}

func nativeRequests(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_requests(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeReset(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_reset(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeSave(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_save(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
	})
}

func nativeScales(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_scales(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativeSetOn(handle uint64, data []byte, id uint64, on uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_set_on(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(id), C.uint32_t(on))
	})
}

func nativeSetPicked(handle uint64, data []byte, id uint64, rows []uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_set_picked(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(id), (*C.uint32_t)(unsafe.SliceData(rows)), C.size_t(len(rows)))
	})
}

func nativeSetText(handle uint64, data []byte, id uint64, text []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_set_text(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(id), (*C.uint8_t)(unsafe.SliceData(text)), C.size_t(len(text)))
	})
}

func nativeShowLayer(handle uint64, data []byte, i uint64, shown uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_show_layer(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(i), C.uint32_t(shown))
	})
}

func nativeStart(handle uint64, data []byte, now float64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_start(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.double(now))
	})
}

func nativeStructure(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_structure(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
	})
}

func nativeSubmission(handle uint64, data []byte, format uint32, names []byte, empty uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_submission(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint32_t(format), (*C.uint8_t)(unsafe.SliceData(names)), C.size_t(len(names)), C.uint32_t(empty))
	})
}

func nativeText(handle uint64, data []byte, index uint64, size []uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_text(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), (*C.uint64_t)(unsafe.SliceData(size)), C.size_t(len(size)))
	})
}

func nativeTextCopy(handle uint64, data []byte, text []byte, offsets []uint32, boxes []float32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_text_copy(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), (*C.uint8_t)(unsafe.SliceData(text)), C.size_t(len(text)), (*C.uint32_t)(unsafe.SliceData(offsets)), C.size_t(len(offsets)), (*C.float)(unsafe.SliceData(boxes)), C.size_t(len(boxes)))
	})
}

func nativeTurnView(handle uint64, data []byte, quarters int32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_turn_view(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.int32_t(quarters))
	})
}

func nativeUndoAnnotation(handle uint64, data []byte, redo uint32) int64 {
	return native(func() C.int64_t {
		return C.pdfr_undo_annotation(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint32_t(redo))
	})
}
