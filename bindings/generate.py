#!/usr/bin/env python3
"""Writes the lowest layer of each language binding from the C header that Blood generates.

    blood build pdfrender --emit cdylib --emit-header /tmp/pdfr.h -o /tmp/libpdfrender.so
    python3 bindings/generate.py /tmp/pdfr.h

A pointer followed by its length becomes one slice. A call that hits a bug in the engine answers 0 and leaves a trap
code; the layers written here turn that into TRAPPED, so the code above them has one number to check.
"""
import pathlib, re, sys

HERE = pathlib.Path(__file__).resolve().parent
TRAPPED = -100
NOTE = "Written by bindings/generate.py from the C header. Do not edit."
CTYPES = {"int64_t": "c_int64", "int32_t": "c_int32", "float": "c_float", "uint64_t": "c_uint64", "uint32_t": "c_uint32", "double": "c_double"}
GO = {"int64_t": "int64", "int32_t": "int32", "uint64_t": "uint64", "uint32_t": "uint32", "uint8_t": "byte", "double": "float64", "float": "float32"}
JNI = {"int64_t": "jlong", "int32_t": "jint", "float": "jfloat", "uint64_t": "jlong", "uint32_t": "jint", "double": "jdouble"}
KOTLIN = {"int64_t": "Long", "int32_t": "Int", "float": "Float", "uint64_t": "Long", "uint32_t": "Int", "double": "Double"}

# Words of Python, JavaScript, Go or Kotlin that a C name may be, and that would not parse there. They get a "_" at the end.
RESERVED = {"as", "case", "class", "default", "del", "delete", "export", "from", "func", "fun", "go", "import", "in", "is", "map", "new", "object",
            "package", "pass", "range", "return", "select", "type", "val", "var", "when", "with"}


def free(name):
    return name + "_" if name in RESERVED else name


def parse(header):
    """[(name, [(kind, name, type)])], with kind "slice", "out" (a pointer to one value) or "value"."""
    functions = []
    for name, params in re.findall(r"extern int64_t pdfr_(\w+)\(([^)]*)\);", header):
        args = []
        for param in params.split(", "):
            kind, star, arg = re.fullmatch(r"(?:const )?(\w+) (\*?)(\w+)", param).groups()
            if arg.endswith("_len"):
                assert args[-1][:2] == ("slice", free(arg[:-4])), param
            elif arg.endswith("_ptr"):
                args.append(("slice", free(arg[:-4]), kind))
            else:
                args.append(("out" if star else "value", free(arg), kind))
        functions.append((name, args))
    declared = len(re.findall(r"\bpdfr_\w+\(", header))
    assert functions and len(functions) == declared, f"read {len(functions)} of {declared} functions"
    return functions


def camel(name, first_upper=False):
    head, *rest = name.split("_")
    return (head.title() if first_upper else head) + "".join(part.title() for part in rest) + "_" * name.endswith("_")


def python(functions):
    lines = [f'"""{NOTE}"""', "from ctypes import c_double, c_float, c_int32, c_int64, c_size_t, c_uint32, c_uint64, c_void_p", "",
             f"TRAPPED = {TRAPPED}", "", "SIGNATURES = {"]
    for name, args in functions:
        types = ["c_void_p, c_size_t" if k == "slice" else "c_void_p" if k == "out" else CTYPES[t] for k, _, t in args]
        lines.append(f'    "{name}": [{", ".join(types)}],')
    lines += ["}", "", "", "class Native:", '    """The functions of `lib`. Slices are bytes or ctypes arrays."""', "",
              "    def __init__(self, lib):", "        self.lib = lib", "        for name, types in SIGNATURES.items():",
              '            function = getattr(lib, "pdfr_" + name)', "            function.argtypes, function.restype = types, c_int64", "",
              "    def checked(self, code):", "        return TRAPPED if code == 0 and self.lib.blood_last_trap_code() else code"]
    for name, args in functions:
        passed = [f"{a}, len({a})" if k == "slice" else a for k, a, _ in args]
        lines += ["", f"    def {name}(self, {', '.join(a for _, a, _ in args)}):",
                  f"        return self.checked(self.lib.pdfr_{name}({', '.join(passed)}))"]
    return "\n".join(lines) + "\n"


def node(functions):
    lines = [f"// {NOTE}", "// `e` is the exports of a WebAssembly instance; a slice is { ptr, len } in its memory.", ""]
    for name, args in functions:
        passed = []
        for kind, arg, ctype in args:
            passed.append(f"{arg}.ptr, {arg}.len" if kind == "slice" else f"{arg}.ptr" if kind == "out" else f"BigInt({arg})" if ctype.endswith("int64_t") else arg)
        lines.append(f"export const {free(camel(name))} = (e, {', '.join(a for _, a, _ in args)}) => Number(e.pdfr_{name}({', '.join(passed)}));")
    return "\n".join(lines) + "\n"


def go(functions):
    lines = [f"// {NOTE}", "", "package bloodpdf", "", "// #include \"pdfr.h\"", 'import "C"', 'import (', '\t"runtime"', '\t"unsafe"', ")", "",
             f"const trapped = {TRAPPED}", "", "// native runs one call on a thread the engine knows, and turns a trap into its own code.",
             "func native(call func() C.int64_t) int64 {", "\truntime.LockOSThread()", "\tdefer runtime.UnlockOSThread()", "\tC.blood_thread_enter()",
             "\tcode := int64(call())", "\tif code == 0 && C.blood_last_trap_code() != 0 {", "\t\treturn trapped", "\t}", "\treturn code", "}"]
    for name, args in functions:
        params = [f"{camel(a)} {'[]' if k == 'slice' else '*' if k == 'out' else ''}{GO[t]}" for k, a, t in args]
        passed = []
        for kind, arg, ctype in args:
            arg = camel(arg)
            passed.append(f"(*C.{ctype})(unsafe.SliceData({arg})), C.size_t(len({arg}))" if kind == "slice"
                          else f"(*C.{ctype})({arg})" if kind == "out" else f"C.{ctype}({arg})")
        lines += ["", f"func native{camel(name, True)}({', '.join(params)}) int64 {{",
                  "\treturn native(func() C.int64_t {", f"\t\treturn C.pdfr_{name}({', '.join(passed)})", "\t})", "}"]
    return "\n".join(lines) + "\n"


def kotlin(functions):
    lines = [f"// {NOTE}", "package dev.karyalabs.bloodpdf", "", "import java.nio.ByteBuffer", "",
             "/** Buffers are direct; their lengths count elements, not bytes. */", "internal object Native {", f"    const val TRAPPED = {TRAPPED}L", ""]
    for name, args in functions:
        params = [f"{camel(a)}: ByteBuffer?, {camel(a)}Len: Long" if k == "slice" else f"{camel(a)}: ByteBuffer" if k == "out" else f"{camel(a)}: {KOTLIN[t]}" for k, a, t in args]
        lines.append(f"    @JvmStatic external fun {camel(name)}({', '.join(params)}): Long")
    return "\n".join(lines) + "\n}\n"


def jni(functions):
    lines = [f"/* {NOTE} */", '#include "pdfr.h"', "#include <jni.h>", "",
             "static void *at(JNIEnv *env, jobject buffer) { return buffer ? (*env)->GetDirectBufferAddress(env, buffer) : NULL; }", "",
             "static jlong checked(int64_t code) { return code == 0 && blood_last_trap_code() ? " + str(TRAPPED) + " : code; }"]
    for name, args in functions:
        params = [f"jobject {a}, jlong {a}_len" if k == "slice" else f"jobject {a}" if k == "out" else f"{JNI[t]} {a}" for k, a, t in args]
        passed = [f"at(env, {a}), (size_t){a}_len" if k == "slice" else f"at(env, {a})" if k == "out" else f"({t}){a}" for k, a, t in args]
        lines += ["", f"JNIEXPORT jlong JNICALL Java_dev_karyalabs_bloodpdf_Native_{camel(name)}(JNIEnv *env, jclass type, {', '.join(params)}) {{",
                  "    (void)env, (void)type;", "    blood_thread_enter();", f"    return checked(pdfr_{name}({', '.join(passed)}));", "}"]
    return "\n".join(lines) + "\n"


def main():
    header = pathlib.Path(sys.argv[1]).read_text()
    functions = parse(header)
    files = {
        "go/pdfr.h": header, "swift/Sources/CBloodPDF/include/pdfr.h": header,
        "python/blood_pdf/_native.py": python(functions), "node/native.mjs": node(functions), "go/native.go": go(functions),
        "kotlin/src/Native.kt": kotlin(functions), "kotlin/native.c": jni(functions),
    }
    for path, text in files.items():
        # The header of a WebAssembly build leaves out the runtime's functions, which the native languages call.
        if path.startswith("node/") or "blood_thread_enter" in header:
            (HERE / path).write_text(text)
    print(f"{len(functions)} functions")


main()
