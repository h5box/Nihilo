#include "hal.h"

extern uint32_t _data[], _edata[], _data_kept[], _bss[], _ebss[];

int main(void);

__attribute__((naked, section(".init"), used)) void _start(void) {
    __asm__("la sp, _stack\n"
            "j begin\n");
}

__attribute__((used, noreturn)) void begin(void) {
    const uint32_t *from = _data_kept;
    for (uint32_t *to = _data; to < _edata;)
        *to++ = *from++;
    for (uint32_t *to = _bss; to < _ebss;)
        *to++ = 0;
    hal_init();
    register uint32_t code __asm__("a0") = (uint32_t)main();
#ifdef __riscv_32e
    register uint32_t exit __asm__("t0") = 93;
#else
    register uint32_t exit __asm__("a7") = 93;
#endif
    __asm__ volatile("ecall" : : "r"(code), "r"(exit));
    for (;;) {
    }
}
