/* chaos.c - does everything the chip can, driven by random numbers that also
 * depend on what the pins read. */
#include "program.h"

#ifndef SEED
#define SEED 0x2545f491
#endif

enum { IO = 3, X = 4, T = 5, LEFT = 6, U = 7, RAM = 8 };
/* Words in the RAM: interrupts so far; bytes to come on the bus, BUS_READ or 0,
 * whether it is in use. */
enum { INTERRUPTS = 0, TO_COME = 4, MODE = 8, IN_USE = 12 };
enum { LOOP = 16, WAIT = 26, QUIET = 49, RANDOM = 100 };
enum { STOPPING = VECTOR + 17, SENDING = VECTOR + 18, IDLE = VECTOR + 22, DONE = VECTOR + 23 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(SP, CHIP_RAM_BASE + CHIP_RAM),
    LI(RAM, CHIP_RAM_BASE),
    LI(X, SEED),
    LI(T, 0xc1),
    SW(T, IO, IO_DIR),
    LI(T, 2),
    SW(T, IO, IO_PULL),
    LI(T, 69), /* 8 MHz / 115200 */
    SW(T, IO, IO_BAUD),
    LI(T, 5), /* 400 kHz */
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
    /* Now and then a letter, */
    ANDI(T, X, 0x700),
    BNE(T, 0, QUIET),
    ANDI(T, X, 0x1f),
    ADDI(T, T, 'A'),
    SW(T, IO, IO_SERIAL),
    /* up to 15 bytes to or from the memory or the display, */
    LW(U, RAM, IN_USE),
    BNE(U, 0, QUIET),
    SW(IO, RAM, IN_USE),
    SHRI(U, X, 28),
    SW(U, RAM, TO_COME),
    SHRI(T, X, 13),
    ANDI(T, T, 1),
    SHLI(U, T, 10), /* BUS_READ */
    SW(U, RAM, MODE),
    ADDI(T, T, 0xa0),
    ANDI(U, X, 0x3000),
    BNE(U, 0, QUIET - 2),
    LI(T, 0x78),
    SW(0, RAM, MODE),
    [QUIET - 2] = ADDI(T, T, BUS_START),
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

    /* With two words on the stack. */
    [VECTOR] = ADDI(SP, SP, -8),
    SW(T, SP, 0),
    SW(U, SP, 4),
    LW(T, IO, IO_PENDING),
    SW(T, IO, IO_PENDING),
    LW(U, RAM, INTERRUPTS),
    ADDI(U, U, 1),
    SW(U, RAM, INTERRUPTS),
    ANDI(T, T, BUS_DONE),
    BEQ(T, 0, DONE),
    /* The next byte on the bus; the last one takes a STOP. */
    LW(U, RAM, TO_COME),
    BEQ(U, 0, IDLE),
    ADDI(U, U, -1),
    SW(U, RAM, TO_COME),
    ANDI(T, X, 0xff),
    BEQ(U, 0, STOPPING),
    J(SENDING),
    [STOPPING] = ADDI(T, T, BUS_STOP | BUS_LAST),
    [SENDING] = LW(U, RAM, MODE),
    OR(T, T, U),
    SW(T, IO, IO_BUS),
    J(DONE),
    [IDLE] = SW(0, RAM, IN_USE),
    [DONE] = LW(T, SP, 0),
    LW(U, SP, 4),
    ADDI(SP, SP, 8),
    MRET,

    /* xorshift */
    [RANDOM] = SHLI(T, X, 13),
    XOR(X, X, T),
    SHRI(T, X, 17),
    XOR(X, X, T),
    SHLI(T, X, 5),
    XOR(X, X, T),
    RET,
};

PROGRAM
