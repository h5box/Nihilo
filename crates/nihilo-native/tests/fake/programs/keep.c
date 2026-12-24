/* keep.c - counts in flash how often it has started, and sets P0 as soon as that is written. */
#ifndef PAGES
#define PAGES 1
#endif
/* Cycles until a timer that comes while the flash is busy. */
#ifndef ALARM
#define ALARM 0
#endif
#include "program.h"

enum { IO = 3, N = 4, PIN = 5, REST = 9 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(PIN, 1),
    SW(PIN, IO, IO_DIR),
    LI(N, ALARM),
    SW(N, IO, IO_ALARM),
    LW(N, IO, IO_KEEP),
    ADDI(N, N, 1),
    SW(N, IO, IO_KEEP),
    SW(PIN, IO, IO_OUT),
    [REST] = WFI,
    J(REST),
};

PROGRAM
