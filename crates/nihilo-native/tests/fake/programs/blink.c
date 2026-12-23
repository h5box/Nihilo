/* blink.c - P0 goes high twice in one block, for 5 and for 3 cycles, with 3 in
 * between, and stays low for the rest of 415. */
#include "program.h"

/* Femtoseconds per cycle. */
#ifndef CYCLE
#define CYCLE 125000000
#endif

enum { IO = 3, ONE = 4, LEFT = 5, LOOP = 6, WAIT = 16 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(LEFT, CYCLE),
    SW(LEFT, IO, IO_CYCLE),
    LI(ONE, 1),
    SW(ONE, IO, IO_DIR),
    NOP,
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
