/* chaos.c - does everything the chip can, driven by random numbers that also
 * depend on what the pins read. */
#include "program.h"

enum { IO = 3, X = 4, T = 5, LEFT = 6, U = 7, RAM = 8, LOOP = 16, WAIT = 26, QUIET = 40, AWAKE = 50 };
enum { RANDOM = 80 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(SP, CHIP_RAM_BASE + CHIP_RAM),
    LI(RAM, CHIP_RAM_BASE),
    LI(X, 0x2545f491),
    LI(T, 0xc1),
    SW(T, IO, IO_DIR),
    LI(T, 2),
    SW(T, IO, IO_PULL),
    LI(T, 69), /* 8 MHz / 115200 */
    SW(T, IO, IO_BAUD),
    LI(T, 5),
    SW(T, IO, IO_SPEED),
    LI(T, TIMER | RECEIVED | BUS_DONE),
    SW(T, IO, IO_ENABLE),
    NOP,
    NOP,
    /* Pins and current at random, two changes in one block. */
    [LOOP] = CALL(RANDOM),
    SW(X, IO, IO_OUT),
    SHRI(T, X, 8),
    SW(T, IO, IO_OUT),
    ANDI(T, X, 0xfff),
    SW(T, IO, IO_LOAD),
    LW(T, IO, IO_IN),
    ADD(X, X, T),
    SHRI(LEFT, X, 20),
    ADDI(LEFT, LEFT, 1),
    [WAIT] = ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, WAIT),
    /* Now and then a letter, a byte on the bus, */
    ANDI(T, X, 0x700),
    BNE(T, 0, QUIET),
    ANDI(T, X, 0x1f),
    ADDI(T, T, 'A'),
    SW(T, IO, IO_SERIAL),
    ANDI(T, X, 0xff),
    LI(U, BUS_START | BUS_STOP),
    OR(T, T, U),
    LW(U, RAM, 4),
    BNE(U, 0, QUIET),
    SW(IO, RAM, 4),
    SW(T, IO, IO_BUS),
    /* and a nap until the timer. */
    [QUIET] = SHRI(T, X, 5),
    ANDI(T, T, 7),
    BNE(T, 0, LOOP),
    ANDI(T, X, 0x7fff),
    ADDI(T, T, 100),
    SW(T, IO, IO_ALARM),
    WFI,
    J(LOOP),

    /* xorshift */
    [RANDOM] = SHLI(T, X, 13),
    XOR(X, X, T),
    SHRI(T, X, 17),
    XOR(X, X, T),
    SHLI(T, X, 5),
    XOR(X, X, T),
    RET,

    /* Counts interrupts in the RAM, with two words on the stack. */
    [VECTOR] = ADDI(SP, SP, -8),
    SW(T, SP, 0),
    SW(U, SP, 4),
    LW(T, IO, IO_PENDING),
    SW(T, IO, IO_PENDING),
    ANDI(U, T, BUS_DONE),
    BEQ(U, 0, VECTOR + 8),
    SW(0, RAM, 4),
    [VECTOR + 8] = LW(U, RAM, 0),
    ADDI(U, U, 1),
    SW(U, RAM, 0),
    LW(T, SP, 0),
    LW(U, SP, 4),
    ADDI(SP, SP, 8),
    MRET,
};

PROGRAM
