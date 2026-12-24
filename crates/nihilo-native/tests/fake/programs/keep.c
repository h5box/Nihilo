/* keep.c - counts in flash how often it has started, and sets P0 as soon as that is written. */
#ifndef PAGES
#define PAGES 1
#endif
#include "program.h"

enum { IO = 3, N = 4, PIN = 5, REST = 7 };

static const instruction code[] = {
    LI(IO, CHIP_IO),     LI(PIN, 1),    SW(PIN, IO, IO_DIR),
    LW(N, IO, IO_KEEP),  ADDI(N, N, 1), SW(N, IO, IO_KEEP),
    SW(PIN, IO, IO_OUT), [REST] = WFI,  J(REST),
};

PROGRAM
