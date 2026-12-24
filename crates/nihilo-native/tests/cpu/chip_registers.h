/* Registers of the made-up chip, for the chip and for its firmware. Of REG_COUNT,
 * REG_FLAG and REG_LEVEL the chip says what it knows (nh_core_steady() and its like), of
 * the others nothing. */
#ifndef CHIP_REGISTERS_H
#define CHIP_REGISTERS_H

enum {
    REG_OUT = 0x40000000,     /* w: a byte for the console */
    REG_NOW = 0x40000004,     /* r: nanoseconds */
    REG_SCRATCH = 0x40000008, /* rw: keeps what is written, in any size */
    REG_READY = 0x4000000c,   /* w: be ready in so many ns; r: 1 when that is over */
    REG_TIMER = 0x40000010,   /* w: interrupt every so many ns, 0 for never */
    REG_ACK = 0x40000014,     /* w: 1 for the timer, 2 for the line; r: what is pending */
    REG_SPEED = 0x40000018,   /* w: bits 0-7 divide the clock, 8-9 wait states */
    REG_RESET = 0x4000001c,   /* w: start again; r: how often it has started */
    REG_COUNT = 0x40000020,   /* rw: a counter */
    REG_PACE = 0x40000024,    /* w: cycles from one count to the next, 0: it stands still */
    REG_FLAG = 0x40000028,    /* w: be 0 for so many ns; r: 1 when that is over */
    REG_TAKE = 0x4000002c,    /* r: the flag, which is 0 after that */
    REG_LEVEL = 0x40000030,   /* rw: 16 bits; those from outside add 1 to them */
    REG_GATE = 0x40000034,    /* w: 1 lets REG_LEVEL read as 0 until 0 is written */
    REG_PIN = 0x40000038,     /* w: like a change of an output, which gives others something to do at once */
    REG_BUSY = 0x4000003c,    /* r: 1 while the flash is written */
    REG_PAGE = 0x40002000,    /* rw: 4 KiB full of REG_SCRATCH */

    /* Of the machine `virt` of QEMU. */
    VIRT_SERIAL = 0x10000000, /* w: a byte for the console */
    VIRT_STATUS = 0x10000005, /* r: ready for the next one */
    VIRT_SWITCH = 0x00100000, /* w: the end */
};
#define CHIP(address) (*(volatile uint32_t *)(address))

#endif
