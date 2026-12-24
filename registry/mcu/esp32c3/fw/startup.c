/* startup.c - from the ROM to main().
 *
 * Direct boot, TRM 7.2: the ROM finds the two words of `magic` at the start of the flash and
 * jumps behind them. Nothing of the ROM is called after that, because its functions moved from
 * one revision of the chip to the next.
 */
#include "esp32c3.h"
#include "hal.h"

int main(void);

/* hal.c; every interrupt and exception comes here. */
void hal_trap(void);

__attribute__((section(".magic"), used)) static const uint32_t magic[2] = {0xaedb041d, 0xaedb041d};

/* From link.ld. */
extern uint32_t _siramcode[], _sramcode[], _eramcode[], _sidata[], _sdata[], _edata[], _sbss[], _ebss[];

/* The core goes to entry 0 for an exception and to entry n for interrupt n (TRM 1.5.2). */
__attribute__((naked, used, section(".vectors"))) static void vectors(void) {
    __asm__(".option push\n .option norvc\n .rept 32\n j %0\n .endr\n .option pop" : : "i"(hal_trap));
}

__attribute__((used, noreturn)) static void prepare(void) {
    const uint32_t *from = _siramcode;
    for (uint32_t *to = _sramcode; to < _eramcode;)
        *to++ = *from++;
    from = _sidata;
    for (uint32_t *to = _sdata; to < _edata;)
        *to++ = *from++;
    for (uint32_t *to = _sbss; to < _ebss;)
        *to++ = 0;
    __asm__ volatile("csrw mtvec, %0" : : "r"((uint32_t)vectors | 1));
    hal_init();
    main();
    for (;;)
        hal_idle();
}

/* The ROM may have left interrupts on. Not `la`, whose first half is relative to pc and here an
 * address in the middle of nowhere: a watch on the stack pointer would take that for an overflow. */
__attribute__((naked, used, section(".init"))) void _start(void) {
    __asm__("csrci mstatus, 8\n lui sp, %%hi(_estack)\n addi sp, sp, %%lo(_estack)\n tail %0" : : "i"(prepare));
}
