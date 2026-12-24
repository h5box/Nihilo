/* rig.h - an RP2354A on the bench together with its core, see cortex_rig.h. Its supplies have 3.3 V, its core 1.1 V,
 * and there is a crystal of 12 MHz. */
#ifndef RIG_H
#define RIG_H

#define RIG_FLASH 0x10000000u
#define RIG_FLASH_BYTES 0x200000
#define RIG_VECTORS 68
#define RIG_STACK 0x20082000u

#include "cortex_rig.h"
#include "regs.h"

/* A write that sets or clears bits, DS 2.1.3 */
void on(uint32_t addr, uint32_t bits);
void off(uint32_t addr, uint32_t bits);
/* Lets go of blocks, bits of RESETS_RESET. */
void unreset(uint32_t blocks);

/* Hz: a period has whole femtoseconds. */
#define ROUNDED 12

/* clk_ref 12 MHz from the crystal, clk_sys and clk_peri 150 MHz, clk_adc 48 MHz, ticks of 1 us */
void rig_fast(void);

#endif
