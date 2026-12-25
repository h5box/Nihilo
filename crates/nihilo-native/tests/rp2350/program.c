#include "program.h"

#include <rp2350_io.h>
#include <string.h>

#define HANDLERS(H)                                                                                                    \
    H(TIMER0_IRQ_0_IRQHandler, 0)                                                                                      \
    H(TIMER1_IRQ_0_IRQHandler, 4)                                                                                      \
    H(USBCTRL_IRQ_IRQHandler, 14)                                                                                      \
    H(PIO1_IRQ_0_IRQHandler, 17)                                                                                       \
    H(UART0_IRQ_IRQHandler, 33)                                                                                        \
    H(UART1_IRQ_IRQHandler, 34)
#include "../bench/cortex_program.c"

/* Where in the RAM of the chip a function of the ROM finds the bytes that it wants */
#define LENT 0x20040000u

static uint32_t home, level; /* where the program goes on, and in which handler */
static bool rom_is_done(void) {
    return dark || (rig_runs() && core()->cpu.pc == home && core()->ipsr == level);
}
static uint32_t rom(uint32_t at, uint32_t a, uint32_t b_, uint32_t c, uint32_t d) {
    uint32_t *x = core()->cpu.x, back = x[14];
    home = core()->cpu.pc, level = core()->ipsr;
    x[0] = a, x[1] = b_, x[2] = c, x[3] = d, x[14] = home | 1;
    core()->cpu.pc = at & ~1u;
    play(NH_CPU_BAD_FETCH, at & ~1u);
    CHECK(run_until(rom_is_done, 10 * NH_S));
    if (dark)
        longjmp(end, 1);
    x[14] = back; /* a handler returns by it */
    return x[0];
}
uint32_t io_rom(const char *code, uint32_t a, uint32_t b_, uint32_t c, uint32_t d) {
    takes_time();
    uint32_t function = rom(get16(0x16), (uint32_t)code[0] | (uint32_t)code[1] << 8, 4, 0, 0);
    CHECK(function);
    return rom(function, a, b_, c, d);
}
uint32_t io_address(const uint8_t *page) {
    memcpy(rig_ram() + (LENT - 0x20000000u), page, 256);
    return LENT;
}
int32_t io_sys_info(uint32_t *to, uint32_t words, uint32_t what) {
    int32_t n = (int32_t)io_rom("GS", LENT, words, what, 0);
    memcpy(to, rig_ram() + (LENT - 0x20000000u), 4 * words);
    return n;
}

void program_start(void) {
    running = NO_HANDLER;
    rig_start();
    rig_ram(); /* and the state stays where it is: moving its 520 KiB for each callback takes minutes */
    hal_init();
}
