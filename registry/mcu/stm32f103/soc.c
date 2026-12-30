/* soc.c - an STM32F103 of medium density: everything around its core. soc/chip.h says what the model is written after;
 * the other files of soc/ and those of the STM32F4 hold the blocks. The file of a chip defines what it has and includes
 * this one. */
#include <stdlib.h>
#include <string.h>

#include "soc/chip.h"

/* Later parts use the names of register bits that earlier ones define. */
/* clang-format off */
#include "soc/clock.c"
#include "soc/functions.c"
#include "mcu/stm32f4/soc/pins.c"
#include "soc/gpio.c"
#include "soc/afio.c"
#include "soc/power.c"
#include "soc/flash.c"
#include "mcu/stm32f4/soc/watchdog.c"
#include "mcu/stm32f4/soc/talk.c"
#include "soc/buses.c"
#include "mcu/stm32f4/soc/usart.c"
#include "soc/requests.c"
#define CITE(g4, g0) "RM chapter 10"
#include "mcu/stm32/soc/dma.c"
#undef CITE
#include "mcu/stm32f4/soc/i2c.c"
#include "mcu/stm32f4/soc/timer.c"
#include "mcu/stm32f4/soc/adc.c"
#include "soc/adc_own.c"
#include "mcu/stm32f4/soc/spi.c"
#include "mcu/stm32f4/soc/crc.c"
/* clang-format on */

/* Where memory lies in the state, or NULL */
static uint8_t *memory(chip *c, uint32_t addr, int bytes) {
    return addr - RAM_BASE <= (uint32_t)(RAM_BYTES - bytes) ? c->ram + (addr - RAM_BASE) : NULL;
}

/* RM 6.3.6: only the RAM and the flash can lose their clock while the core sleeps, and nothing but DMA would notice. */
static void clocks_in_sleep(nh_part *p, const chip *c) {
    if ((c->rcc.on[AHB] & SRAMEN) == 0 && (c->rcc.on[AHB] & BIT(0)))
        refuse(p, "DMA while the core sleeps and the RAM has no clock then (SRAMEN in RCC_AHBENR)");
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
    else
        spi_heard(p, c, talk - TALK_SPI, m);
    settle(p, c);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    (void)good;
    chip *c = state;
    begin(p, c);
    int talk = port - NH_CHIP_PORT;
    if (talk < TALK_SPI)
        usart_sent(p, c, talk, m);
    settle(p, c);
}

static void power_off(nh_part *p, chip *c) {
    (void)p, (void)c;
}

#define CORE_KIND NH_CORTEX_M3
#include "mcu/stm32f4/soc/frame.c"
