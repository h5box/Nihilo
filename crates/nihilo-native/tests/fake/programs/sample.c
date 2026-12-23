/* sample.c - measures every 206 cycles. */
#include "program.h"

enum { IO = 3, LEFT = 5, LOOP = 1, WAIT = 3 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    [LOOP] = LW(0, IO, IO_MEASURE),
    LI(LEFT, 50), /* turns of 4 cycles */
    [WAIT] = ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, WAIT),
    J(LOOP),
};

PROGRAM
