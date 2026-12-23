/* nap.c - sleeps from cycle 8 on, and turns P1 over whenever P0 has changed. */
#include "program.h"

enum { IO = 3, T = 4, PIN = 5, SLEEP = 6 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(T, 2),
    SW(T, IO, IO_DIR),
    LI(T, PIN0),
    SW(T, IO, IO_ENABLE),
    NOP,
    [SLEEP] = WFI,
    J(SLEEP),
    [VECTOR] = SW(T, IO, IO_PENDING),
    LI(6, 2),
    XOR(PIN, PIN, 6),
    SW(PIN, IO, IO_OUT),
    MRET,
};

PROGRAM
