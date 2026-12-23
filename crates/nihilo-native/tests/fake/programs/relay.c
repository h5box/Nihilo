/* relay.c - passes on what the serial port receives, with a `+` before each end
 * of line. A queue in the RAM lies between the interrupt and the main loop. */
#include "program.h"

enum { IO = 3, RAM = 4, HEAD = 5, TAIL = 6, T = 7, U = 8, BYTE = 9 };
enum { LOOP = 10, SOMETHING = 14, PLAIN = 23, SEND = 26, WAIT = SEND + 1, STORE = VECTOR + 1 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(RAM, CHIP_RAM_BASE),
    LI(SP, CHIP_RAM_BASE + CHIP_RAM),
    LI(T, 69), /* 8 MHz / 115200 */
    SW(T, IO, IO_BAUD),
    LI(T, RECEIVED),
    SW(T, IO, IO_ENABLE),
    LI(HEAD, 0),
    LI(TAIL, 0),
    NOP,
    [LOOP] = BNE(HEAD, TAIL, SOMETHING),
    J(LOOP),
    NOP,
    NOP,
    [SOMETHING] = ADD(U, RAM, TAIL),
    LB(BYTE, U, 0),
    ADDI(TAIL, TAIL, 1),
    ANDI(TAIL, TAIL, 127),
    LI(T, '\n'),
    BNE(BYTE, T, PLAIN),
    LI(10, '+'),
    CALL(SEND),
    NOP,
    [PLAIN] = ADD(10, BYTE, 0),
    CALL(SEND),
    J(LOOP),
    /* Sends the byte in register 10. */
    [SEND] = SW(10, IO, IO_SERIAL),
    [WAIT] = LW(11, IO, IO_PENDING),
    ANDI(11, 11, SENT),
    BEQ(11, 0, WAIT),
    SW(11, IO, IO_PENDING),
    RET,
    [VECTOR] = LI(12, RECEIVED),
    [STORE] = SW(12, IO, IO_PENDING),
    LW(12, IO, IO_SERIAL),
    ADD(13, RAM, HEAD),
    SB(12, 13, 0),
    ADDI(HEAD, HEAD, 1),
    ANDI(HEAD, HEAD, 127),
    MRET,
};

PROGRAM
