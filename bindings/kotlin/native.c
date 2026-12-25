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

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_annotations(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_annotations((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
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

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_permissions(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_permissions((uint64_t)handle, at(env, data), (size_t)data_len));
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

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_render(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index, jdouble scale, jint x, jint y, jint w, jint h, jobject out, jlong out_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_render((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index, (double)scale, (uint32_t)x, (uint32_t)y, (uint32_t)w, (uint32_t)h, at(env, out), (size_t)out_len));
}

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_save(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_save((uint64_t)handle, at(env, data), (size_t)data_len));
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

JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_structure(JNIEnv *env, jclass type, jlong handle, jobject data, jlong data_len, jlong index) {
    (void)env, (void)type;
    blood_thread_enter();
    return checked(pdfr_structure((uint64_t)handle, at(env, data), (size_t)data_len, (uint64_t)index));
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
