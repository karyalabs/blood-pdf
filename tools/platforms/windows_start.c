/* What Microsoft's msvcrt.lib would add to a DLL: the entry point, thread-local storage, stack probing and setjmp. With this and
   mingw-w64's import libraries the Windows DLL links on Linux. On Windows itself, link with Visual Studio's libraries instead. */
int _fltused = 0x9875;
unsigned int _tls_index;

#pragma section(".tls", read, write)
#pragma section(".tls$ZZZ", read, write)
#pragma section(".CRT$XLA", read)
#pragma section(".CRT$XLZ", read)
__declspec(allocate(".tls")) char _tls_start = 0;
__declspec(allocate(".tls$ZZZ")) char _tls_end = 0;
typedef void(__stdcall *Callback)(void *, unsigned long, void *);
__declspec(allocate(".CRT$XLA")) Callback __xl_a = 0;
__declspec(allocate(".CRT$XLZ")) Callback __xl_z = 0;

#pragma section(".rdata$T", read)
__declspec(allocate(".rdata$T")) const struct {
    void *start, *end;
    unsigned int *index;
    Callback *callbacks;
    unsigned int zero_fill, flags;
} _tls_used = {&_tls_start, &_tls_end, &_tls_index, &__xl_a + 1, 0, 0};

int __stdcall _DllMainCRTStartup(void *module, unsigned long reason, void *reserved) {
    (void)module, (void)reason, (void)reserved;
    return 1;
}

#if defined(__x86_64__)
__asm__(".globl __chkstk\n"
        "__chkstk:\n"
        "  pushq %rcx\n"
        "  pushq %rax\n"
        "  leaq 24(%rsp), %rcx\n"
        "1: cmpq $4096, %rax\n"
        "  jb 2f\n"
        "  subq $4096, %rcx\n"
        "  orq $0, (%rcx)\n"
        "  subq $4096, %rax\n"
        "  jmp 1b\n"
        "2: subq %rax, %rcx\n"
        "  orq $0, (%rcx)\n"
        "  popq %rax\n"
        "  popq %rcx\n"
        "  ret\n"
        ".globl _setjmp\n"
        "_setjmp: jmp *__imp___intrinsic_setjmp(%rip)\n");
#endif
