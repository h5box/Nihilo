/* dig.c - takes 0x6f0 bytes of stack, then 4 more every 1000 cycles, 20 times, and
 * keeps them. */
#include "program.h"

enum { LEFT = 5, STEPS = 6, LOOP = 3, WAIT = 4, STAY = 9 };

static const instruction code[] = {
    LI(SP, CHIP_RAM_BASE + CHIP_RAM - 0x6f0),
    LI(STEPS, 20),
    NOP,
    [LOOP] = LI(LEFT, 249), /* turns of 4 cycles */
    [WAIT] = ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, WAIT),
    ADDI(SP, SP, -4),
    ADDI(STEPS, STEPS, -1),
    BNE(STEPS, 0, LOOP),
    [STAY] = J(STAY),
};

PROGRAM
