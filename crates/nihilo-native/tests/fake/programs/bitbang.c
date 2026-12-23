/* bitbang.c - an I2C controller made of two pins: P4 is SDA, P5 is SCL. Writes
 * two bytes to a memory at TARGET, reads them back and says on the serial port
 * what it got, with a `!` for every missing acknowledge. */
#include "program.h"

#ifndef TARGET
#define TARGET 0x50
#endif
/* Turns of the loop between two changes of a pin. */
#ifndef PACE
#define PACE 1
#endif

enum { IO = 3, PINS = 4, T = 5, LEFT = 6, BYTE = 7, BIT = 8, LINK = 9, LINK2 = 10, GOT = 11, ACK = 12, ARG = 13 };
enum { SDA = 16, SCL = 32 };
enum {
    MAIN = 0,
    PUT = 60,
    PUT_BIT = PUT + 2,
    PUT_LOW = PUT_BIT + 7,
    PUT_CLOCK = PUT_LOW + 1,
    PUT_DONE = 100,
    GET = 120,
    GET_BIT = GET + 4,
    CLOCK = 160,
    DELAY = 180,
    DELAYED = DELAY + 1,
    SET = 190,
    START = 200,
    STOP = 215,
    SAY = 230,
    SAYING = SAY + 1,
    VERDICT = 240,
    GOOD = VERDICT + 4
};

/* PINS has a 1 for every pin that is pulled low. */
#define PULL_LOW(pin_) LI(T, pin_), OR(PINS, PINS, T), CALL(SET)
#define LET_GO(pin_) LI(T, ~(uint32_t)(pin_)), AND(PINS, PINS, T), CALL(SET)
#define KEEP(link_) ADD(link_, 1, 0)
#define BACK(link_)                                                                                                    \
    { .op = OP_JR, .a = link_ }

static const instruction code[] = {
    [MAIN] = LI(IO, CHIP_IO),
    LI(SP, CHIP_RAM_BASE + CHIP_RAM),
    LI(PINS, 0),
    LI(T, 69), /* 8 MHz / 115200 */
    SW(T, IO, IO_BAUD),
    CALL(START),
    LI(BYTE, TARGET * 2),
    CALL(PUT),
    LI(BYTE, 0x10),
    CALL(PUT),
    LI(BYTE, 'x'),
    CALL(PUT),
    LI(BYTE, 'y'),
    CALL(PUT),
    CALL(STOP),
    CALL(START),
    LI(BYTE, TARGET * 2),
    CALL(PUT),
    LI(BYTE, 0x10),
    CALL(PUT),
    CALL(START),
    LI(BYTE, TARGET * 2 + 1),
    CALL(PUT),
    LI(ACK, SDA),
    CALL(GET),
    LI(ACK, 0),
    CALL(GET),
    CALL(STOP),
    LI(ARG, '\n'),
    CALL(SAY),
    WFI,

    /* BYTE, then a look at the acknowledge. */
    [PUT] = KEEP(LINK2),
    LI(BIT, 8),
    [PUT_BIT] = ANDI(T, BYTE, 0x80),
    SHLI(BYTE, BYTE, 1),
    BEQ(T, 0, PUT_LOW),
    LET_GO(SDA),
    J(PUT_CLOCK + 2),
    [PUT_LOW] = PULL_LOW(SDA),
    CALL(CLOCK),
    ADDI(BIT, BIT, -1),
    BNE(BIT, 0, PUT_BIT),
    LET_GO(SDA),
    CALL(CLOCK),
    CALL(VERDICT),
    BACK(LINK2),

    /* Reads eight bits, answers with the pin mask in ACK, and says them. */
    [GET] = KEEP(LINK2),
    LET_GO(SDA),
    [GET_BIT] = LI(BIT, 8),
    LI(ARG, 0),
    [GET_BIT + 2] = CALL(CLOCK),
    SHLI(ARG, ARG, 1),
    OR(ARG, ARG, GOT),
    ADDI(BIT, BIT, -1),
    BNE(BIT, 0, GET_BIT + 2),
    OR(PINS, PINS, ACK),
    CALL(SET),
    CALL(CLOCK),
    LET_GO(SDA),
    CALL(SAY),
    BACK(LINK2),

    /* SCL high and low again; GOT is SDA in between. */
    [CLOCK] = KEEP(LINK),
    LET_GO(SCL),
    LW(GOT, IO, IO_IN),
    ANDI(GOT, GOT, SDA),
    SHRI(GOT, GOT, 4),
    PULL_LOW(SCL),
    BACK(LINK),

    [DELAY] = LI(LEFT, PACE),
    [DELAYED] = ADDI(LEFT, LEFT, -1),
    BNE(LEFT, 0, DELAYED),
    RET,

    [SET] = SW(PINS, IO, IO_DIR),
    J(DELAY),

    [START] = KEEP(LINK),
    LET_GO(SDA),
    LET_GO(SCL),
    PULL_LOW(SDA),
    PULL_LOW(SCL),
    BACK(LINK),

    [STOP] = KEEP(LINK),
    PULL_LOW(SDA),
    LET_GO(SCL),
    LET_GO(SDA),
    BACK(LINK),

    /* Sends ARG and waits until it is gone. */
    [SAY] = SW(ARG, IO, IO_SERIAL),
    [SAYING] = LW(T, IO, IO_PENDING),
    ANDI(T, T, SENT),
    BEQ(T, 0, SAYING),
    SW(T, IO, IO_PENDING),
    RET,

    [VERDICT] = KEEP(LINK),
    BEQ(GOT, 0, GOOD),
    LI(ARG, '!'),
    CALL(SAY),
    [GOOD] = BACK(LINK),
};

PROGRAM
