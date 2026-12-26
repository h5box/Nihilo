/* soc.c - an AT32M412 or AT32M416: everything around its core. soc/chip.h says what the model is written after; the
 * other files of soc/ and those of the STM32F4 hold the blocks. The file of a chip says which one it is and includes
 * this one. */
#include <math.h>
#include <stdlib.h>
#include <string.h>

/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
/* name, position in the vector table: RM table 1-3 */
#define IRQ_LIST(I) \
    I(WWDT, 0) I(PVM, 1) I(TAMP_STAMP, 2) I(ERTC_WKUP, 3) I(FLASH, 4) I(CRM, 5) I(EXINT0, 6) I(EXINT1, 7) \
    I(EXINT2, 8) I(EXINT3, 9) I(EXINT4, 10) I(DMA1_CHANNEL1, 11) I(DMA1_CHANNEL2, 12) I(DMA1_CHANNEL3, 13) \
    I(DMA1_CHANNEL4, 14) I(DMA1_CHANNEL5, 15) I(DMA1_CHANNEL6, 16) I(DMA1_CHANNEL7, 17) I(ADC1_2, 18) \
    I(CAN1_TX, 19) I(CAN1_RX, 20) I(CAN1_STAT, 21) I(CAN1_ERR, 22) I(EXINT9_5, 23) I(TMR1_BRK_TMR9, 24) \
    I(TMR1_OVF_TMR10, 25) I(TMR1_TRG_HALL_TMR11, 26) I(TMR1_CH, 27) I(TMR3, 29) I(TMR4, 30) I(I2C1_EVT, 31) \
    I(I2C1_ERR, 32) I(I2C2_EVT, 33) I(I2C2_ERR, 34) I(SPI1, 35) I(SPI2, 36) I(USART1, 37) I(USART2, 38) \
    I(EXINT15_10, 40) I(ERTC_ALARM, 41) I(TMR6_DAC, 54) I(TMR7, 55) I(CMP2_1, 64) I(FPU, 81) I(DMAMUX, 94)
/* clang-format on */
enum { IRQS = 95 };

/* name, base, bytes, register that enables its clock, bit in it, kind, number among its kind: RM 2.4, 4.3.8 to
 * 4.3.10. The registers of the comparators lie among those of SCFG (RM table 2-1): their lines are for what they bring
 * to pads. */
#define BLOCK_LIST(B)                                                                                                  \
    B(GPIOA, 0x40020000, 0x400, AHB1, 0, gpio_kind, 0)                                                                 \
    B(GPIOB, 0x40020400, 0x400, AHB1, 1, gpio_kind, 1)                                                                 \
    B(GPIOC, 0x40020800, 0x400, AHB1, 2, gpio_kind, 2)                                                                 \
    B(GPIOF, 0x40021400, 0x400, AHB1, 5, gpio_kind, 5)                                                                 \
    B(CRC, 0x40023000, 0x400, AHB1, 12, crc_kind, 0)                                                                     \
    B(CRM, 0x40023800, 0x400, FREE, 0, rcc_kind, 0)                                                                    \
    B(FLASH, 0x40023c00, 0x400, FREE, 0, flash_kind, 0)                                                                \
    B(DMA1, 0x40026000, 0x100, AHB1, 22, dma_kind, 0)                                                                    \
    B(DMAMUX, 0x40026100, 0x100, AHB1, 22, dmamux_kind, 0) \
    B(DEBUG, 0xe0042000, 0x400, FREE, 0, debug_kind, 0)                                                                \
    B(TMR3, 0x40000400, 0x400, APB1, 1, timer_kind, 1)                                                                     \
    B(TMR4, 0x40000800, 0x400, APB1, 2, timer_kind, 2)                                                                     \
    B(TMR6, 0x40001000, 0x400, APB1, 4, timer_kind, 3)                                                                     \
    B(TMR7, 0x40001400, 0x400, APB1, 5, timer_kind, 4)                                                                     \
    B(ERTC, 0x40002800, 0x400, FREE, 0, rtc_kind, 0)                                                                   \
    B(WWDT, 0x40002c00, 0x400, APB1, 11, wwdg_kind, 0)                                                                 \
    B(WDT, 0x40003000, 0x400, FREE, 0, iwdg_kind, 0)                                                                   \
    B(SPI2, 0x40003800, 0x400, APB1, 14, spi_kind, 1)                                                                    \
    B(USART2, 0x40004400, 0x400, APB1, 17, usart_kind, 1)                                                                  \
    B(I2C1, 0x40005400, 0x400, APB1, 21, i2c_kind, 0)                                                                    \
    B(I2C2, 0x40005800, 0x400, APB1, 22, i2c_kind, 1)                                                                    \
    B(CAN1, 0x40006400, 0x400, APB1, 25, absent, 0)                                                                    \
    B(PWC, 0x40007000, 0x400, APB1, 28, pwr_kind, 0)                                                                   \
    B(DAC, 0x40007400, 0x400, APB1, 29, absent, 0)                                                                     \
    B(TMR1, 0x40010000, 0x400, APB2, 0, timer_kind, 0)                                                                     \
    B(USART1, 0x40011000, 0x400, APB2, 4, usart_kind, 0)                                                                   \
    B(ADC1, 0x40012000, 0x100, APB2, 8, adc_kind, 0)                                                                     \
    B(ADC2, 0x40012100, 0x100, APB2, 9, adc_kind, 1)                                                                     \
    B(ADCCOM, 0x40012300, 0x100, APB2, 8, adc_common_kind, 0)                                                                   \
    B(SPI1, 0x40013000, 0x400, APB2, 12, spi_kind, 0)                                                                    \
    B(SCFG, 0x40013800, 0x100, APB2, 14, syscfg_kind, 0)                                                               \
    B(EXINT, 0x40013c00, 0x400, FREE, 0, exti_kind, 0)                                                                 \
    B(TMR9, 0x40014000, 0x400, APB2, 16, timer_kind, 5)                                                                    \
    B(TMR10, 0x40014400, 0x400, APB2, 17, timer_kind, 6)                                                                   \
    B(TMR11, 0x40014800, 0x400, APB2, 18, timer_kind, 7)                                                                   \
    B(OP, 0x40013b00, 0x100, APB2, 14, absent, 0)                                                                      \
    B(CMP1, 0x40000000, 0, APB2, 14, absent, 0)                                                                        \
    B(CMP2, 0x40000100, 0, APB2, 14, absent, 1)

#include "soc/chip.h"

/* Later parts use the names of register bits that earlier ones define. */
/* clang-format off */
#include "soc/names.c"
#include "soc/clock.c"
#include "soc/functions.c"
#include "mcu/stm32f4/soc/pins.c"
#include "soc/scfg.c"
#include "mcu/stm32f4/soc/rtc.c"
#include "soc/power.c"
#include "soc/flash.c"
#include "mcu/stm32f4/soc/watchdog.c"
#include "soc/buses.c"
#include "mcu/stm32f4/soc/talk.c"
#include "mcu/stm32f4/soc/usart.c"
#include "mcu/stm32f4/soc/spi.c"
#define CITE(g4, g0) "RM chapter 9"
#include "mcu/stm32/soc/dma.c"
#include "soc/dmamux.c"
#undef CITE
#define CITE(g4, g0) "RM chapter 11"
#include "mcu/stm32/soc/i2c.c"
#undef CITE
#define CITE(g4, g0) "RM chapter 14"
#include "mcu/stm32/soc/timer.c"
#include "soc/timer_own.c"
#include "mcu/stm32f4/soc/adc.c"
#include "soc/adc_own.c"
#define CRC_IDR_BITS 0xffu /* RM 10.3.2 */
#define CRC_INIT_COUNTS_AT_ONCE false /* RM 10.3.4 */
#include "mcu/stm32/soc/crc.c"
/* clang-format on */

static uint8_t *memory(chip *c, uint32_t addr, int bytes) {
    return addr - RAM_BASE <= (uint32_t)(RAM_BYTES - bytes) ? c->ram + (addr - RAM_BASE) : NULL;
}

/* RM 4.3.11 to 4.3.13, as with an STM32F4: that a block has no clock while the core sleeps changes nothing for one that
 * only works when the core asks it to. */
static void clocks_in_sleep(nh_part *p, const chip *c) {
    uint32_t stopped = 0;
    for (int bus = 0; bus < BUSES; bus++)
        stopped |= c->rcc.on[bus] & ~c->rcc.in_sleep[bus];
    for (int n = 0; stopped && n < REGISTER_BLOCKS; n++)
        if (n != B_PWC && n != B_SCFG && n != B_CRC && n != B_FLASH && block_on(c, n) && blocks[n].bus != FREE &&
            !(c->rcc.on[blocks[n].bus] & c->rcc.in_sleep[blocks[n].bus] & clock_bits(n)))
            refuse(p, "a block whose clock is on and stops while the core sleeps (CRM_xLPEN)");
}

/* DEBUG lies among the registers of the core, but Artery has put it there. */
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

/* No converter to analog is modelled yet that could want to know. */
static void dac_line(nh_part *p, chip *c, int line) {
    (void)p, (void)c, (void)line;
}

static void dac_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges) {
    (void)p, (void)c, (void)timer, (void)what, (void)edges;
}

static uint32_t dac_listens(const chip *c, int timer) {
    (void)c, (void)timer;
    return 0;
}

#include "mcu/stm32f4/soc/frame.c"
