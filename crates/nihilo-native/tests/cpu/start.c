/* Start-up code and system calls for test firmware. The numbers of the calls are
 * those of Linux, so the same image runs under qemu-riscv32. */
#include "firmware.h"

extern uint32_t _data[], _edata[], _data_kept[], _bss[], _ebss[], _fast[], _efast[], _fast_kept[];

#ifdef __arm__
extern uint32_t _stack[];
void _start(void);
__attribute__((section(".init"), used)) static const struct {
    uint32_t *stack;
    void (*reset)(void);
} vectors = {_stack, _start};

__attribute__((naked, used)) void _start(void) {
    __asm__("ldr r0, =_stack\nmov sp, r0\nbl begin\n");
}

/* Linux has other numbers there. */
static uint32_t call(uint32_t number, uint32_t a, uint32_t b, uint32_t c) {
    /* In r7, which the compiler may want to keep. */
    uint32_t n = number == 64 ? 4 : 1;
    register uint32_t r0 __asm__("r0") = a;
    register uint32_t r1 __asm__("r1") = b;
    register uint32_t r2 __asm__("r2") = c;
    __asm__ volatile("mov r12, r7\nmov r7, %1\nsvc 0\nmov r7, r12"
                     : "+r"(r0)
                     : "r"(n), "r"(r1), "r"(r2)
                     : "r12", "memory");
    return r0;
}
#else
__attribute__((naked, section(".init"), used)) void _start(void) {
    __asm__("la sp, _stack\n"
            "j begin\n");
}

#ifdef __riscv_32e
#define NUMBER "t0"
#else
#define NUMBER "a7"
#endif

static uint32_t call(uint32_t number, uint32_t a, uint32_t b, uint32_t c) {
    register uint32_t n __asm__(NUMBER) = number;
    register uint32_t a0 __asm__("a0") = a;
    register uint32_t a1 __asm__("a1") = b;
    register uint32_t a2 __asm__("a2") = c;
    __asm__ volatile("ecall" : "+r"(a0) : "r"(n), "r"(a1), "r"(a2) : "memory");
    return a0;
}
#endif

void put(const void *data, uint32_t size) {
    call(64, 1, (uint32_t)data, size);
}

__attribute__((noreturn)) void leave(uint32_t code) {
    for (;;)
        call(93, code, 0, 0);
}

__attribute__((used, noreturn)) void begin(void) {
    const uint32_t *from = _data_kept;
    for (uint32_t *to = _data; to < _edata;)
        *to++ = *from++;
    from = _fast_kept;
    for (uint32_t *to = _fast; to < _efast;)
        *to++ = *from++;
    for (uint32_t *to = _bss; to < _ebss;)
        *to++ = 0;
    leave((uint32_t)main());
}
