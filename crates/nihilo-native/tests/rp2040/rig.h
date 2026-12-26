/* rig.h - an RP2040 on the bench together with its core, see cortex_rig.h. Its supplies have 3.3 V, its core 1.1 V,
 * and there is a crystal of 12 MHz. The ROM starts what stands in the first 256 bytes of the flash; the rig plays it,
 * with the bytes of boot2.c. */
#ifndef RIG_H
#define RIG_H

#define RIG_FLASH 0x10000000u
#define RIG_FLASH_BYTES 0x200000
#define RIG_TABLE 0x100
#define RIG_VECTORS 42
#define RIG_STACK 0x20042000u
#define RIG_ENTRY 0x20041f00u
#define RIG_BOOTS() rig_boots()

#include "cortex_rig.h"
#include "regs.h"

/* What boot2.c does, up to the first instruction of the program */
void rig_boots(void);

/* A write that sets or clears bits, DS 2.1.2 */
void on(uint32_t addr, uint32_t bits);
void off(uint32_t addr, uint32_t bits);
/* Lets go of blocks, bits of RESETS_RESET. */
void unreset(uint32_t blocks);

/* Hz: a period has whole femtoseconds. */
#define ROUNDED 12
#define RIG_HERTZ 125000000

/* What tests that this chip shares with the RP2350 have to know: bits of RESETS_RESET, numbers of interrupts, and
 * the divider of a UART for 1 MBd */
enum {
    R_ADC = BIT(0),
    R_PINS = BIT(5) | BIT(8),
    R_PWM = BIT(14),
    R_SPI0 = BIT(16),
    R_UART0 = BIT(22),
    R_USB = BIT(24),
    IRQ_PWM = 4,
    IRQ_USB = 5,
    IRQ_SPI0 = 18,
    IRQ_UART0 = 20,
    IRQ_ADC = 22,
    UART_1M_WHOLE = 7,
    UART_1M_64TH = 52,
};

/* clk_ref 12 MHz from the crystal, clk_sys and clk_peri 125 MHz, clk_adc 48 MHz, ticks of 1 us */
void rig_fast(void);

#endif
