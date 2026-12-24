/* chip.h - what programs know about the chip. */
#ifndef CHIP_H
#define CHIP_H

#define CHIP_FLASH 0x4000
#define CHIP_RAM_BASE 0x20000000u
#define CHIP_RAM 0x800

/* Registers, words from CHIP_IO on. */
#define CHIP_IO 0x40000000u
enum {
    IO_OUT = 0,      /* level of the pins that are outputs */
    IO_DIR = 4,      /* 1: output */
    IO_IN = 8,       /* what the pins read */
    IO_PULL = 12,    /* 1: pulled up */
    IO_TICKS = 16,   /* cycles since the clock last changed */
    IO_ALARM = 20,   /* TIMER is pending so many cycles after the write; 0: never */
    IO_REPEAT = 24,  /* and again after so many; 0: once */
    IO_PENDING = 28, /* causes; a 1 written clears it */
    IO_ENABLE = 32,  /* causes that interrupt */
    IO_CYCLE = 36,   /* length of a cycle in femtoseconds */
    IO_BAUD = 40,    /* cycles per bit of the serial port: P2 sends, P3 receives */
    IO_SERIAL = 44,  /* write: send a byte; read: the one received */
    IO_SPEED = 48,   /* cycles per quarter of a bit on the bus: P4 SDA, P5 SCL */
    IO_BUS = 52,     /* write: BUS_ command; read: the byte, or'ed with BUS_NACK */
    IO_LOAD = 56,    /* microamperes it draws */
    IO_MEASURE = 60, /* read: writes supply and temperature into the log */
    IO_PRINT = 64,   /* write: a letter for the console, if there is one */
    IO_KEEP = 68,    /* the last word of the flash; a write takes 100 us */
    IO_LEAP = 72     /* a mistake of this model: it starts the core anew, so many microseconds later, at once */
};

enum { TIMER = 1, RECEIVED = 2, SENT = 4, BUS_DONE = 8, PIN0 = 16, CAUSES = 31 };
enum { BUS_START = 0x100, BUS_STOP = 0x200, BUS_READ = 0x400, BUS_LAST = 0x800, BUS_NACK = 0x100 };

/* Where an interrupt goes on. */
#define CHIP_VECTOR 0x100u

#endif
