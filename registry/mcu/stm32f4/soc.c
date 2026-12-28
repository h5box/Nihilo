/* soc.c - an STM32F4: everything around its core. soc/chip.h says what the model is written after; the
 * other files of soc/ hold the blocks, and frame.c what holds them together. The file of a chip defines what it has and
 * includes this one. */
#include <stdlib.h>
#include <string.h>

#include "soc/chip.h"

/* Later parts use the names of register bits that earlier ones define. */
/* clang-format off */
#include "soc/clock.c"
#include "soc/functions.c"
#include "soc/pins.c"
#include "soc/gpio.c"
#include "soc/syscfg.c"
#include "soc/rtc.c"
#include "soc/power.c"
#include "soc/flash.c"
#include "soc/watchdog.c"
#include "soc/talk.c"
#include "soc/usart.c"
#include "soc/dma.c"
#include "soc/i2c.c"
#include "soc/timer.c"
#include "soc/adc.c"
#include "soc/adc_own.c"
#include "soc/dac.c"
#include "soc/spi.c"
#include "soc/can_bits.c"
#include "soc/can.c"
#include "soc/usb.c"
#include "soc/crc.c"
#include "soc/rng.c"
/* clang-format on */

/* Where memory lies in the state, or NULL */
static uint8_t *memory(chip *c, uint32_t addr, int bytes) {
    if (addr - RAM_BASE <= (uint32_t)(RAM_BYTES - bytes))
        return c->ram + (addr - RAM_BASE);
    if (c->dma.moves) /* RM 2.3.1 */
        return NULL;
    if (addr - CCM_BASE <= (uint32_t)(CCM_BYTES - bytes) && (c->rcc.on[AHB1] & CCMDATARAMEN))
        return c->ccm + (addr - CCM_BASE);
    return NULL;
}

/* RM 7.3.15 to 7.3.19: a block whose bit in RCC_xLPENR is 0 has no clock while the core sleeps. That changes nothing
 * for one that only works when the core asks it to. In a Stop mode none has a clock anyway. */
static void clocks_in_sleep(nh_part *p, const chip *c) {
    uint32_t stopped = 0;
    for (int bus = 0; bus < BUSES; bus++)
        stopped |= c->rcc.on[bus] & ~c->rcc.in_sleep[bus];
    for (int n = 0; stopped && n < REGISTER_BLOCKS; n++)
        if (n != B_PWR && n != B_SYSCFG && n != B_CRC && n != B_FLASH && block_on(c, n) && blocks[n].bus != FREE &&
            !(c->rcc.on[blocks[n].bus] & c->rcc.in_sleep[blocks[n].bus] & clock_bits(n)))
            refuse(p, "a block whose clock is on and stops while the core sleeps (RCC_xLPENR)");
}

/* DBGMCU lies among the registers of the core, but ST has put it there. */
static bool of_debug(uint32_t addr) {
    return addr >> 10 == 0xe0042000 >> 10;
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    chip *c = state;
    begin(p, c);
    int talk = port - NH_CHIP_PORT;
    if (talk < TALK_SPI)
        usart_heard(p, c, talk, m);
    else if (talk < TALK_CAN)
        spi_heard(p, c, talk - TALK_SPI, m);
    else if (talk < TALK_USB)
        can_heard(p, c, talk - TALK_CAN, m);
    else
        usb_heard(p, c, m);
    settle(p, c);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    chip *c = state;
    begin(p, c);
    int talk = port - NH_CHIP_PORT;
    if (talk < TALK_SPI)
        usart_sent(p, c, talk, m);
    else if (talk >= TALK_CAN && talk < TALK_USB)
        can_sent(p, c, talk - TALK_CAN, m, good);
    settle(p, c);
}

static void power_off(nh_part *p, chip *c) {
    dac_power_off(p, c);
}

#include "soc/frame.c"
