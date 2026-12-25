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

func nativeAnnotations(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_annotations(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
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

func nativePermissions(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_permissions(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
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

func nativeRender(handle uint64, data []byte, index uint64, scale float64, x uint32, y uint32, w uint32, h uint32, out []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_render(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index), C.double(scale), C.uint32_t(x), C.uint32_t(y), C.uint32_t(w), C.uint32_t(h), (*C.uint8_t)(unsafe.SliceData(out)), C.size_t(len(out)))
	})
}

func nativeSave(handle uint64, data []byte) int64 {
	return native(func() C.int64_t {
		return C.pdfr_save(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)))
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

func nativeStructure(handle uint64, data []byte, index uint64) int64 {
	return native(func() C.int64_t {
		return C.pdfr_structure(C.uint64_t(handle), (*C.uint8_t)(unsafe.SliceData(data)), C.size_t(len(data)), C.uint64_t(index))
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
