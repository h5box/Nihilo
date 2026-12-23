/* Start-up code and system calls for test firmware. The numbers of the calls are
 * those of Linux, so the same image runs under qemu-riscv32. */
#include "firmware.h"

extern uint32_t _data[], _edata[], _data_kept[], _bss[], _ebss[];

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
    for (uint32_t *to = _bss; to < _ebss;)
        *to++ = 0;
    leave((uint32_t)main());
}
