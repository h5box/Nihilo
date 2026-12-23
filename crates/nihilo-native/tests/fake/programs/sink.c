/* sink.c - takes 0x6f0 bytes of stack, then 20 times 4 more, and measures after each
 * step. The fifth step is one too many. */
#include "program.h"

enum { IO = 3, LEFT = 4, LOOP = 3, STAY = 7 };

static const instruction code[] = {
    LI(IO, CHIP_IO),       LI(SP, CHIP_RAM_BASE + CHIP_RAM - 0x6f0),
    LI(LEFT, 20),          [LOOP] = ADDI(SP, SP, -4),
    LW(0, IO, IO_MEASURE), ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, LOOP),    [STAY] = J(STAY),
};

PROGRAM
