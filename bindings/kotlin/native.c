/* Written by bindings/generate.py from the C header. Do not edit. */
#include "pdfr.h"
#include <jni.h>

static void *at(JNIEnv *env, jobject buffer) { return buffer ? (*env)->GetDirectBufferAddress(env, buffer) : NULL; }

static jlong checked(int64_t code) { return code == 0 && blood_last_trap_code() ? -100 : code; }

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_addAnnotation(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jobject record, jlong record_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_add_annotation((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, at(env, record), (size_t)record_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_addFont(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong slot, jobject font, jlong font_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_add_font((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)slot, at(env, font), (size_t)font_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_addPicture(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jobject record, jlong record_len, jlong width, jlong height, jobject pixels, jlong pixels_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_add_picture((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, at(env, record), (size_t)record_len, (uint64_t)width, (uint64_t)height, at(env, pixels), (size_t)pixels_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_annotations(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_annotations((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_attachment(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_attachment((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_attachments(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_attachments((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_canUndo(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_can_undo((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_changeAnnotation(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jobject record, jlong record_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_change_annotation((uint64_t)handle, at(env, data), (size_t)data_len, at(env, record), (size_t)record_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_changeLine(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jlong line, jobject was, jlong was_len, jobject text, jlong text_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_change_line((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, (uint64_t)line, at(env, was), (size_t)was_len, at(env, text), (size_t)text_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_changePicture(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jlong number, jobject areas, jlong areas_len, jlong w, jlong h, jobject bytes, jlong bytes_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_change_picture((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, (uint64_t)number, at(env, areas), (size_t)areas_len, (uint64_t)w, (uint64_t)h, at(env, bytes), (size_t)bytes_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_close(JNIEnv *env, jclass type, jlong handle) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_close((uint64_t)handle));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_copy(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jobject out, jlong out_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_copy((uint64_t)handle, at(env, data), (size_t)data_len, at(env, out), (size_t)out_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_deleteAnnotation(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong id) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_delete_annotation((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)id));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editAttach(JNIEnv *env, jclass type, jlong handle, jobject name, jlong name_len, jobject mime, jlong mime_len, jobject description, jlong description_len, jobject body, jlong body_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_attach((uint64_t)handle, at(env, name), (size_t)name_len, at(env, mime), (size_t)mime_len, at(env, description), (size_t)description_len, at(env, body), (size_t)body_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editBlank(JNIEnv *env, jclass type, jlong handle, jdouble width, jdouble height) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_blank((uint64_t)handle, (double)width, (double)height));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editClose(JNIEnv *env, jclass type, jlong handle) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_close((uint64_t)handle));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editCopy(JNIEnv *env, jclass type, jlong handle, jobject out, jlong out_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_copy((uint64_t)handle, at(env, out), (size_t)out_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editDetail(JNIEnv *env, jclass type, jlong handle, jint which, jobject text, jlong text_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_detail((uint64_t)handle, (uint32_t)which, at(env, text), (size_t)text_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editFinish(JNIEnv *env, jclass type, jlong handle) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_finish((uint64_t)handle));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editLeaveOut(JNIEnv *env, jclass type, jlong handle, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_leave_out((uint64_t)handle, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editLock(JNIEnv *env, jclass type, jlong handle, jobject user, jlong user_len, jobject owner, jlong owner_len, jint rights, jobject random, jlong random_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_lock((uint64_t)handle, at(env, user), (size_t)user_len, at(env, owner), (size_t)owner_len, (uint32_t)rights, at(env, random), (size_t)random_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editNew(JNIEnv *env, jclass type, jobject handle) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_new(at(env, handle)));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editObject(JNIEnv *env, jclass type, jlong handle, jobject text, jlong text_len, jobject body, jlong body_len, jobject keep, jlong keep_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_object((uint64_t)handle, at(env, text), (size_t)text_len, at(env, body), (size_t)body_len, at(env, keep), (size_t)keep_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editOrder(JNIEnv *env, jclass type, jlong handle, jobject order, jlong order_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_order((uint64_t)handle, at(env, order), (size_t)order_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editOutline(JNIEnv *env, jclass type, jlong handle, jobject record, jlong record_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_outline((uint64_t)handle, at(env, record), (size_t)record_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editPutOn(JNIEnv *env, jclass type, jlong handle, jlong index, jint flags, jobject body, jlong body_len, jobject resources, jlong resources_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_put_on((uint64_t)handle, (uint64_t)index, (uint32_t)flags, at(env, body), (size_t)body_len, at(env, resources), (size_t)resources_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editSmaller(JNIEnv *env, jclass type, jlong handle, jdouble dots, jint quality) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_smaller((uint64_t)handle, (double)dots, (uint32_t)quality));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editTake(JNIEnv *env, jclass type, jlong handle, jlong doc, jobject data, jlong data_len, jobject picks, jlong picks_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_take((uint64_t)handle, (uint64_t)doc, at(env, data), (size_t)data_len, at(env, picks), (size_t)picks_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_editUnlock(JNIEnv *env, jclass type, jlong handle) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_edit_unlock((uint64_t)handle));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_export(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong from_value, jlong to, jint format) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_export((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)from_value, (uint64_t)to, (uint32_t)format));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_fields(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_fields((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_flowLine(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jlong line, jobject was, jlong was_len, jobject text, jlong text_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_flow_line((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, (uint64_t)line, at(env, was), (size_t)was_len, at(env, text), (size_t)text_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_fontFiles(JNIEnv *env, jclass type, jlong slot, jobject out, jlong out_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_font_files((uint64_t)slot, at(env, out), (size_t)out_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_fontWanted(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_font_wanted((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_fonts(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_fonts((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_info(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_info((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_layers(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_layers((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_lines(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_lines((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_links(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_links((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_open(JNIEnv *env, jclass type, jobject data, jlong data_len, jobject password, jlong password_len, jobject handle) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_open(at(env, data), (size_t)data_len, at(env, password), (size_t)password_len, at(env, handle)));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_opening(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_opening((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_outline(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_outline((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_pageLabels(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_page_labels((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_pageSize(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jobject size, jlong size_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_page_size((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, at(env, size), (size_t)size_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_pageTime(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_page_time((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_permissions(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_permissions((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_pictures(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_pictures((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_press(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong id) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_press((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)id));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_printCopy(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_print_copy((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_recolor(JNIEnv *env, jclass type, jobject pixels, jlong pixels_len, jint paper, jint ink) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_recolor(at(env, pixels), (size_t)pixels_len, (uint32_t)paper, (uint32_t)ink));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_redact(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jobject areas, jlong areas_len, jlong color) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_redact((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, at(env, areas), (size_t)areas_len, (int64_t)color));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_render(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jdouble scale, jint x, jint y, jint w, jint h, jobject out, jlong out_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_render((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, (double)scale, (uint32_t)x, (uint32_t)y, (uint32_t)w, (uint32_t)h, at(env, out), (size_t)out_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_requests(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_requests((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_reset(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_reset((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_save(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_save((uint64_t)handle, at(env, data), (size_t)data_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_scales(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_scales((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_setOn(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong id, jint on) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_set_on((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)id, (uint32_t)on));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_setPicked(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong id, jobject rows, jlong rows_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_set_picked((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)id, at(env, rows), (size_t)rows_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_setText(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong id, jobject text, jlong text_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_set_text((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)id, at(env, text), (size_t)text_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_showLayer(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong i, jint shown) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_show_layer((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)i, (uint32_t)shown));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_start(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jdouble now) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_start((uint64_t)handle, at(env, data), (size_t)data_len, (double)now));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_structure(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_structure((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_submission(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jint format, jobject names, jlong names_len, jint empty) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_submission((uint64_t)handle, at(env, data), (size_t)data_len, (uint32_t)format, at(env, names), (size_t)names_len, (uint32_t)empty));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_text(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jobject size, jlong size_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_text((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, at(env, size), (size_t)size_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_textCopy(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jobject text, jlong text_len, jobject offsets, jlong offsets_len, jobject boxes, jlong boxes_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_text_copy((uint64_t)handle, at(env, data), (size_t)data_len, at(env, text), (size_t)text_len, at(env, offsets), (size_t)offsets_len, at(env, boxes), (size_t)boxes_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_turnView(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jint quarters) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_turn_view((uint64_t)handle, at(env, data), (size_t)data_len, (int32_t)quarters));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_undoAnnotation(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jint redo) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_undo_annotation((uint64_t)handle, at(env, data), (size_t)data_len, (uint32_t)redo));
}
