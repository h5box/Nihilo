/* rig.h - an STM32F4 on the bench together with its core, see cortex_rig.h. Its supplies have 3.3 V. */
#ifndef RIG_H
#define RIG_H

#define RIG_FLASH 0x08000000u
#define RIG_FLASH_BYTES 0x100000
#define RIG_VECTORS 98
#define RIG_STACK 0x20020000u

#include "cortex_rig.h"
#include "regs.h"

#define PIN_VDD PIN_VDD_19

/* As rig_start(), with a crystal of so many Hz at the inputs of HSE */
void rig_start_with(double crystal);

/* 168 MHz from HSI through the PLL, with the clocks of all ports and SYSCFG on */
void rig_fast(void);
/* The same with an oscillator that is off by some part */
void rig_fast_off(double error);

#endif
