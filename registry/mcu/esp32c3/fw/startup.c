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
extern uint32_t _siramcode[], _sramcode[], _sfirst[], _eramcode[], _sidata[], _sdata[], _edata[], _sbss[], _ebss[];

/* The core goes to entry 0 for an exception and to entry n for interrupt n (TRM 1.5.2). */
__attribute__((naked, used, section(".vectors"))) static void vectors(void) {
    __asm__(".option push\n .option norvc\n .rept 32\n j %0\n .endr\n .option pop" : : "i"(hal_trap));
}

/* Nobody reads this but flash_faster(), so it is not in the cache before, and nobody trusts it if it is wrong there. */
#define STEP 0x9e3779b9u /* some mixture of ones and zeros */
#define LINE(n)                                                                                                        \
    STEP * (8 * n), STEP * (8 * n + 1), STEP * (8 * n + 2), STEP * (8 * n + 3), STEP * (8 * n + 4),                    \
        STEP * (8 * n + 5), STEP * (8 * n + 6), STEP * (8 * n + 7)
__attribute__((aligned(32))) static const volatile uint32_t pattern[] = {
    LINE(0u), LINE(1u), LINE(2u), LINE(3u), LINE(4u), LINE(5u), LINE(6u), LINE(7u),
};

/* The ROM leaves the cache reading the flash with 20 MHz over one data line: 1175 cycles for a line of 32 bytes. Here
 * it gets 80 MHz and two lines for address and data: 168 cycles. Both were measured on a chip of revision 0.4, which
 * read 200 times 8 KiB like this without a wrong word (examples/truth). The command is 0xbb, with 24 bits of address
 * and 4 clocks in which both lines stay high, or the flash could take what it sees there for its continuous mode. The
 * registers are set as ESP-IDF does it for its mode DIO (Apache-2.0, esp_rom_spiflash_config_readmode).
 *
 * If the pattern does not come back right, everything is as it was, and hal_flash_is_fast() says so. This lies in
 * RAM and calls nothing: no code may come from the flash meanwhile. */
static bool fast;
__attribute__((section(".flashmode"), noinline)) static bool flash_faster(void) {
    uint32_t ctrl = SPI0_CTRL, clock = SPI0_CLOCK, user = SPI0_USER, user1 = SPI0_USER1, user2 = SPI0_USER2;
    /* The line may still be coming from which this was called, for 14.6 us. A round takes 3 cycles or more, which
     * even with 160 MHz are 18 us; nothing counts cycles yet. */
    for (uint32_t n = 0; n < 1000; n++)
        __asm__ volatile("");
    SPI0_USER = user | USR_DUMMY;
    SPI0_USER1 = 23u << 26 | 3;   /* 24 bits of address, 4 clocks */
    SPI0_USER2 = 7u << 28 | 0xbb; /* 8 bits */
    SPI0_CTRL = ctrl | SPI0_FASTRD_MODE | SPI0_FREAD_DIO | SPI0_FDUMMY_OUT | SPI0_D_POL | SPI0_Q_POL;
    SPI0_CLOCK = SPI0_CLK_EQU_SYSCLK; /* that of the PLL, 80 MHz */
    __asm__ volatile("fence");
    uint32_t wrong = 0, wanted = 0;
    for (uint32_t i = 0; i < sizeof pattern / sizeof pattern[0]; i++, wanted += STEP)
        wrong |= pattern[i] ^ wanted;
    if (!wrong)
        return true;
    SPI0_CLOCK = clock;
    SPI0_CTRL = ctrl;
    SPI0_USER2 = user2;
    SPI0_USER1 = user1;
    SPI0_USER = user;
    __asm__ volatile("fence");
    return false;
}
bool hal_flash_is_fast(void) {
    return fast;
}

__attribute__((used, noreturn)) static void prepare(void) {
    const uint32_t *from = _siramcode;
    uint32_t *to = _sramcode;
    while (to < _sfirst)
        *to++ = *from++;
    bool is_fast = flash_faster();
    while (to < _eramcode)
        *to++ = *from++;
    from = _sidata;
    for (uint32_t *to = _sdata; to < _edata;)
        *to++ = *from++;
    for (uint32_t *to = _sbss; to < _ebss;)
        *to++ = 0;
    fast = is_fast;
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
