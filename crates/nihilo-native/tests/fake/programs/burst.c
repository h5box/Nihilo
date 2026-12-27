/* burst.c - P0 pulses ten times, 50 us high and as long low, and stays high; 10 ms later it goes low for good. A branch
 * that is taken needs two cycles of 125 ns. */
#include "program.h"

enum { IO = 3, ONE = 4, LEFT = 5, COUNT = 6, LOOP = 6, HIGH = 9, LOW = 14, REST = 22, END = 27 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(LEFT, 125000000),
    SW(LEFT, IO, IO_CYCLE),
    LI(ONE, 1),
    SW(ONE, IO, IO_DIR),
    LI(COUNT, 10),
    [LOOP] = SW(ONE, IO, IO_OUT),
    LI(LEFT, 100),
    NOP,
    [HIGH] = ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, HIGH),
    SW(0, IO, IO_OUT),
    LI(LEFT, 100),
    NOP,
    [LOW] = ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, LOW),
    ADDI(COUNT, COUNT, -1),
    BNE(COUNT, 0, LOOP),
    SW(ONE, IO, IO_OUT),
    LI(LEFT, 20000),
    NOP,
    NOP,
    [REST] = ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, REST),
    SW(0, IO, IO_OUT),
    NOP,
    NOP,
    [END] = J(END),
};

PROGRAM
