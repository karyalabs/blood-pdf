// Written by bindings/generate.py from the C header. Do not edit.
package dev.karyalabs.bloodpdf

import java.nio.ByteBuffer

/** Buffers are direct; their lengths count elements, not bytes. */
internal object Native {
    const val TRAPPED = -100L

    @JvmStatic external fun addAnnotation(handle: Long, data: ByteBuffer?, dataLen: Long, index: Long, record: ByteBuffer?, recordLen: Long): Long
    @JvmStatic external fun addFont(handle: Long, data: ByteBuffer?, dataLen: Long, slot: Long, font: ByteBuffer?, fontLen: Long): Long
    @JvmStatic external fun annotations(handle: Long, data: ByteBuffer?, dataLen: Long, index: Long): Long
    @JvmStatic external fun canUndo(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun changeAnnotation(handle: Long, data: ByteBuffer?, dataLen: Long, record: ByteBuffer?, recordLen: Long): Long
    @JvmStatic external fun close(handle: Long): Long
    @JvmStatic external fun copy(handle: Long, data: ByteBuffer?, dataLen: Long, out: ByteBuffer?, outLen: Long): Long
    @JvmStatic external fun deleteAnnotation(handle: Long, data: ByteBuffer?, dataLen: Long, id: Long): Long
    @JvmStatic external fun export(handle: Long, data: ByteBuffer?, dataLen: Long, fromValue: Long, to: Long, format: Int): Long
    @JvmStatic external fun fields(handle: Long, data: ByteBuffer?, dataLen: Long, index: Long): Long
    @JvmStatic external fun fontFiles(slot: Long, out: ByteBuffer?, outLen: Long): Long
    @JvmStatic external fun fontWanted(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun info(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun layers(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun links(handle: Long, data: ByteBuffer?, dataLen: Long, index: Long): Long
    @JvmStatic external fun open(data: ByteBuffer?, dataLen: Long, password: ByteBuffer?, passwordLen: Long, handle: ByteBuffer): Long
    @JvmStatic external fun opening(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun outline(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun pageLabels(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun pageSize(handle: Long, data: ByteBuffer?, dataLen: Long, index: Long, size: ByteBuffer?, sizeLen: Long): Long
    @JvmStatic external fun permissions(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun printCopy(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun recolor(pixels: ByteBuffer?, pixelsLen: Long, paper: Int, ink: Int): Long
    @JvmStatic external fun render(handle: Long, data: ByteBuffer?, dataLen: Long, index: Long, scale: Double, x: Int, y: Int, w: Int, h: Int, out: ByteBuffer?, outLen: Long): Long
    @JvmStatic external fun save(handle: Long, data: ByteBuffer?, dataLen: Long): Long
    @JvmStatic external fun setOn(handle: Long, data: ByteBuffer?, dataLen: Long, id: Long, on: Int): Long
    @JvmStatic external fun setPicked(handle: Long, data: ByteBuffer?, dataLen: Long, id: Long, rows: ByteBuffer?, rowsLen: Long): Long
    @JvmStatic external fun setText(handle: Long, data: ByteBuffer?, dataLen: Long, id: Long, text: ByteBuffer?, textLen: Long): Long
    @JvmStatic external fun showLayer(handle: Long, data: ByteBuffer?, dataLen: Long, i: Long, shown: Int): Long
    @JvmStatic external fun structure(handle: Long, data: ByteBuffer?, dataLen: Long, index: Long): Long
    @JvmStatic external fun text(handle: Long, data: ByteBuffer?, dataLen: Long, index: Long, size: ByteBuffer?, sizeLen: Long): Long
    @JvmStatic external fun textCopy(handle: Long, data: ByteBuffer?, dataLen: Long, text: ByteBuffer?, textLen: Long, offsets: ByteBuffer?, offsetsLen: Long, boxes: ByteBuffer?, boxesLen: Long): Long
    @JvmStatic external fun turnView(handle: Long, data: ByteBuffer?, dataLen: Long, quarters: Int): Long
    @JvmStatic external fun undoAnnotation(handle: Long, data: ByteBuffer?, dataLen: Long, redo: Int): Long
}
