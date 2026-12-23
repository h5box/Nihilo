/* deep.c - takes DEPTH bytes of stack, gives them back and goes to sleep. More than
 * there are lead below the RAM. */
#include "program.h"

static const instruction code[] = {
    LI(SP, CHIP_RAM_BASE + CHIP_RAM), NOP, ADDI(SP, SP, -DEPTH), NOP, ADDI(SP, SP, DEPTH), WFI, J(5),
};

PROGRAM
