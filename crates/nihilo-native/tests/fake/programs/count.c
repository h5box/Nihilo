/* count.c - counts without end; an interrupt every 1000 cycles turns P0 over. */
#include "program.h"

enum { IO = 3, T = 4, PIN = 5, COUNT = 6, LOOP = 12 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(SP, CHIP_RAM_BASE + CHIP_RAM),
    LI(T, 1),
    SW(T, IO, IO_DIR),
    LI(T, TIMER),
    SW(T, IO, IO_ENABLE),
    LI(T, 1000),
    SW(T, IO, IO_REPEAT),
    SW(T, IO, IO_ALARM),
    /* A block of 40 cycles. */
    [LOOP] = NOP,
    [LOOP + 36] = ADDI(COUNT, COUNT, 1),
    J(LOOP),
    [VECTOR] = LI(7, TIMER),
    SW(7, IO, IO_PENDING),
    XOR(PIN, PIN, 7),
    SW(PIN, IO, IO_OUT),
    MRET,
};

PROGRAM
