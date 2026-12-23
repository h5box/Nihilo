/* poll.c - waits for P1 to go low, then for it to go high; each time it sends a
 * letter, the next of the alphabet, and turns P0 over. */
#include "program.h"

enum { IO = 3, LETTER = 4, LEVEL = 5, WANTED = 6, T = 7, PIN = 8, LOOP = 12, SEEN = 15, SENDING = 21 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(T, 1),
    SW(T, IO, IO_DIR),
    LI(T, 2),
    SW(T, IO, IO_PULL),
    LI(T, 69), /* 8 MHz / 115200 */
    SW(T, IO, IO_BAUD),
    LI(LETTER, 'a'),
    LI(WANTED, 0),
    LI(PIN, 0),
    NOP,
    NOP,
    [LOOP] = LW(LEVEL, IO, IO_IN),
    ANDI(LEVEL, LEVEL, 2),
    BNE(LEVEL, WANTED, LOOP),
    [SEEN] = LI(T, 2),
    XOR(WANTED, WANTED, T),
    LI(T, 1),
    XOR(PIN, PIN, T),
    SW(PIN, IO, IO_OUT),
    SW(LETTER, IO, IO_SERIAL),
    [SENDING] = LW(T, IO, IO_PENDING),
    ANDI(T, T, SENT),
    BEQ(T, 0, SENDING),
    SW(T, IO, IO_PENDING),
    ADDI(LETTER, LETTER, 1),
    J(LOOP),
};

PROGRAM
