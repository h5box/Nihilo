/* bus.h - the part of hal.h that drivers need, on the bench: an I2C controller
 * with one part on its bus, and what can go wrong between the two. */
#ifndef BUS_H
#define BUS_H

#include "bench.h"
#include "hal.h"

#include <setjmp.h>

typedef struct bus {
    bench *part;
    int port;
    uint8_t address;
    double hertz;

    int error;             /* if not 0, transfers are given up with it */
    int errors;            /* so many of them, then the bus is free; -1: all */
    long refused;          /* number of the byte that is not acknowledged, -1: none */
    long limit;            /* if not 0, no transfer gets more bytes than this acknowledged */
    long reset_at;         /* the processor is reset in front of this byte, -1: never */
    jmp_buf reset;         /* and goes on here */
    const uint8_t *answer; /* bytes for the next read, instead of those of the part */
    double hurry;          /* seconds by which hal_sleep_ms() is too short */
    double fast;           /* by which part its clock is too fast, 0.02 for 2 % */

    long bytes; /* on the bus so far, addresses included */
    int transfers, longest;
} bus;
extern bus BUS;

/* A new bus at 400 kHz on which all is well. */
void bus_new(bench *part, int port, uint8_t address);

#endif
