/* refresh.c - sends pictures of 1024 bytes to the display at 0x3c, one after the
 * other, a byte per interrupt as real firmware does. Byte n of picture k is
 * 7n + 13k + n/256. P0 goes high when an acknowledge is missing. */
#include "program.h"

/* Femtoseconds per cycle, and cycles per quarter of a bit. */
#ifndef CYCLE
#define CYCLE 125000000
#endif
#ifndef QUARTER
#define QUARTER 5
#endif

enum { IO = 3, LEFT = 4, BYTE = 5, PICTURE = 6, T = 7, U = 8, AT = 9 };
enum { LOOP = 12, NEXT = 18, LAST = 32, SLEEP = 36, GOOD = VECTOR + 7 };

static const instruction code[] = {
    LI(IO, CHIP_IO),
    LI(SP, CHIP_RAM_BASE + CHIP_RAM),
    LI(T, CYCLE),
    SW(T, IO, IO_CYCLE),
    LI(T, QUARTER),
    SW(T, IO, IO_SPEED),
    LI(T, BUS_DONE),
    SW(T, IO, IO_ENABLE),
    LI(T, 1),
    SW(T, IO, IO_DIR),
    LI(PICTURE, 0),
    NOP,
    [LOOP] = LI(T, BUS_START | 0x78),
    SW(T, IO, IO_BUS),
    CALL(SLEEP),
    LI(AT, 0),
    LI(LEFT, 1024),
    ADD(BYTE, PICTURE, 0),
    /* The byte, then the next one. */
    [NEXT] = SHRI(T, AT, 8),
    ADD(T, T, BYTE),
    ANDI(T, T, 0xff),
    ADDI(LEFT, LEFT, -1),
    BEQ(LEFT, 0, LAST),
    SW(T, IO, IO_BUS),
    CALL(SLEEP),
    ADDI(AT, AT, 1),
    ADDI(BYTE, BYTE, 7),
    J(NEXT),
    [LAST] = LI(U, BUS_STOP),
    OR(T, T, U),
    SW(T, IO, IO_BUS),
    J(SLEEP + 10),
    [SLEEP] = WFI,
    RET,
    [SLEEP + 10] = WFI,
    ADDI(PICTURE, PICTURE, 13),
    J(LOOP),
    [VECTOR] = LI(10, BUS_DONE),
    SW(10, IO, IO_PENDING),
    LW(10, IO, IO_BUS),
    ANDI(10, 10, BUS_NACK),
    BEQ(10, 0, GOOD),
    LI(11, 1),
    SW(11, IO, IO_OUT),
    [GOOD] = MRET,
};

PROGRAM
