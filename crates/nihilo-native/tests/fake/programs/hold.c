/* hold.c - drives P0 high, pulls P1 up, draws 20 mA and goes to sleep. */
#include "program.h"

enum { IO = 3, T = 4, SLEEP = 8 };

static const instruction code[] = {
    LI(IO, CHIP_IO),    LI(T, 1),           SW(T, IO, IO_DIR), SW(T, IO, IO_OUT),
    LI(T, 2),           SW(T, IO, IO_PULL), LI(T, 20000), /* microamperes */
    SW(T, IO, IO_LOAD), [SLEEP] = WFI,      J(SLEEP),
};

PROGRAM
