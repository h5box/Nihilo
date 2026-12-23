/* sleep.c - sleeps between interrupts of its timer, every 8000 cycles. Each
 * turns P0 over; every tenth sends a letter. */
#include "program.h"

enum { IO = 3, COUNT = 4, T = 5, PIN = 6, LETTER = 7, LOOP = 14, OUT = VECTOR + 10 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(SP, CHIP_RAM_BASE + CHIP_RAM),
    LI(T, 1),
    SW(T, IO, IO_DIR),
    LI(T, 69), /* 8 MHz / 115200 */
    SW(T, IO, IO_BAUD),
    LI(T, 8000),
    SW(T, IO, IO_REPEAT),
    SW(T, IO, IO_ALARM),
    LI(T, TIMER),
    SW(T, IO, IO_ENABLE),
    LI(T, 300), /* microamperes */
    SW(T, IO, IO_LOAD),
    LI(LETTER, 'A'),
    [LOOP] = WFI,
    J(LOOP),
    [VECTOR] = LI(T, TIMER),
    SW(T, IO, IO_PENDING),
    XOR(PIN, PIN, T),
    SW(PIN, IO, IO_OUT),
    ADDI(COUNT, COUNT, 1),
    ADDI(8, COUNT, -10),
    BNE(8, 0, OUT),
    LI(COUNT, 0),
    SW(LETTER, IO, IO_SERIAL),
    ADDI(LETTER, LETTER, 1),
    [OUT] = MRET,
};

PROGRAM
