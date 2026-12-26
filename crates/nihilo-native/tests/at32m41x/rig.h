/* rig.h - an AT32M412 on the bench together with its core, see cortex_rig.h. Its supply has 3.3 V. */
#ifndef RIG_H
#define RIG_H

#define RIG_FLASH 0x08000000u
#define RIG_FLASH_BYTES 0x20000
#define RIG_VECTORS 111
#define RIG_STACK 0x20004000u
#define PINS (PIN_VDD + 1) /* the last of the package */

#include "cortex_rig.h"
#include "regs.h"

/* As rig_start(), with a crystal of so many Hz at the inputs of HEXT */
void rig_start_with(double crystal);
/* The same at those of LEXT */
void rig_start_low(double crystal);

/* 180 MHz from HICK through the PLL at 1.3 V, with the clocks of all ports and SCFG on */
void rig_fast(void);
#define FAST 180e6 /* Hz, and that of all buses then */

/* Pin `bit` of a port, as a multiplexed function `iomux`; 0 to 3 for the mode: input, output, that, analog */
void pin_mode(int port, int bit, uint32_t mode);
void pin_function(int port, int bit, uint32_t iomux);
/* Channel `ch` of DMA1: moves `count` items between a register and memory for a request of RM table 9-3. */
void channel(int ch, uint32_t request, uint32_t reg, uint32_t memory, uint32_t count, uint32_t ctrl);

#endif
