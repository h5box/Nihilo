/* leap.c - makes the model of the chip push its core ahead in the middle of a run. */
#include "program.h"

enum { IO = 3, N = 4, REST = 3 };

static const instruction code[] = {
    LI(IO, CHIP_IO), LI(N, 200), SW(N, IO, IO_LEAP), [REST] = WFI, J(REST),
};

PROGRAM
