/* rig.h - an AT32M412 on the bench together with its core, see cortex_rig.h. Its supply has 3.3 V. */
#ifndef RIG_H
#define RIG_H

#define RIG_FLASH 0x08000000u
#define RIG_FLASH_BYTES 0x20000
#define RIG_VECTORS 111
#define RIG_STACK 0x20004000u

#include "cortex_rig.h"
#include "regs.h"

/* As rig_start(), with a crystal of so many Hz at the inputs of HEXT */
void rig_start_with(double crystal);

/* 180 MHz from HICK through the PLL at 1.3 V, with the clocks of all ports and SCFG on */
void rig_fast(void);

#endif
