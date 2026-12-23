/* copy.c - P0 is made what P1 reads, every 8 cycles. */
#include "program.h"

/* Femtoseconds per cycle. */
#ifndef CYCLE
#define CYCLE 125000000
#endif

enum { IO = 3, T = 4, LOOP = 6 };

static const instruction code[] = {
    LI(IO, CHIP_IO),           LI(T, CYCLE),  SW(T, IO, IO_CYCLE), LI(T, 1), SW(T, IO, IO_DIR), NOP,
    [LOOP] = LW(T, IO, IO_IN), SHRI(T, T, 1), SW(T, IO, IO_OUT),   J(LOOP),
};

PROGRAM
