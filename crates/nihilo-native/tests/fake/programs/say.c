/* say.c - says the next letter of the alphabet on the console of the chip in cycle
 * 2 and every 1000 cycles after it. */
#include "program.h"

enum { IO = 3, LETTER = 4, LEFT = 5, LOOP = 2, WAIT = 8 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(LETTER, 'a'),
    [LOOP] = SW(LETTER, IO, IO_PRINT),
    ADDI(LETTER, LETTER, 1),
    LI(LEFT, 248), /* turns of 4 cycles */
    NOP,
    [WAIT] = ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, WAIT),
    J(LOOP),
};

PROGRAM
