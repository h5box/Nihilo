/* blink.c - P0 goes high for GAP + 2 cycles, twice in one block, then waits. */
#include "program.h"

enum { IO = 3, ONE = 4, LEFT = 5, LOOP = 4, WAIT = 14 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(ONE, 1),
    SW(ONE, IO, IO_DIR),
    LI(SP, CHIP_RAM_BASE + CHIP_RAM),
    [LOOP] = SW(ONE, IO, IO_OUT),
    NOP,
    NOP,
    NOP,
    SW(0, IO, IO_OUT),
    NOP,
    SW(ONE, IO, IO_OUT),
    NOP,
    SW(0, IO, IO_OUT),
    LI(LEFT, 100),
    [WAIT] = ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, WAIT),
    J(LOOP),
};

PROGRAM
