/* live.h - a device on the table that says how it is, and hears what to do, over the cable to a computer.
 *
 * `nihilo dev --device` shows it beside the simulated one, by the names that the program gives here.
 *
 *     static const live_channel SAYS[] = {{"volts VSENSE", "V", 1000}, {"angle pivot", "rad", 10000}};
 *     static const live_number TAKES[] = {{"speed pivot", "rad/s", 1000, -2000, 2000}};
 *     static uint8_t room[128];
 *     static live on_cable;
 *     static void put(void *to, const uint8_t *bytes, size_t n) { (void)to; hal_uart_write(BOARD_SERIAL, bytes, n); }
 *
 *     live_begin(&on_cable, &(live_setup){.says = SAYS, .channels = 2, .takes = TAKES, .numbers = 1, .room = room,
 *                                         .bytes = sizeof room, .baud = 115200, .at_once = 2, .put = put});
 *     for (;;) {
 *         while ((c = hal_uart_get(BOARD_SERIAL)) >= 0)
 *             live_byte(&on_cable, (uint8_t)c);
 *         live_beat(&on_cable);
 *         live_told(&on_cable, 0, &speed);    in 1/1000 rad/s, as TAKES has it
 *         if (!live_ordered(&on_cable))
 *             speed = 0;                      nobody holds the button any more: what `safe` of the joints says
 *         ...
 *         live_row(&on_cable, (int32_t[]){supply_mv, angle});
 *     }
 *
 * What is ordered counts only while a person at the computer holds a button and the cable is whole: 0.3 s after the
 * last sign of that live_ordered() is false, or after `silence_ms` if the machine needs another time. It stays false
 * until the button has been let go and pressed once more, also if the signs go on, and the computer is told that the
 * machine has stopped by itself. This is no emergency stop, which has a wire of its own.
 *
 * Through a network instead of a cable: `.look_only = true`. Whoever is in the network can read then what the device
 * says, but nobody moves it. radio/esp-at/test/live is such a program.
 *
 * Nothing here waits, if `at_once` is right. What finds no room is left out and counted. Not for interrupts: all of it
 * from the main loop.
 */
#ifndef LIVE_H
#define LIVE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    const char *name; /* as `rows` of `nihilo dev` has it: "volts V3V3", "angle pivot" */
    const char *unit; /* SI, or "C"; both together at most 56 characters */
    int32_t per_unit; /* 1000: said in thousandths of the unit */
} live_channel;

/* A number that the computer may order. */
typedef struct {
    const char *name;    /* "speed left" */
    const char *unit;    /* as people are to type it; both together at most 56 characters */
    int32_t per_unit;    /* 1000: in thousandths of the unit, as what follows and what live_told() gives */
    int32_t least, most; /* nothing beyond gets to the program */
} live_number;

enum {
    LIVE_CHANNELS = 30,
    LIVE_NUMBERS = 12,
    LIVE_ORDER = 64, /* bytes of one order */
    LIVE_LEAST_ROOM = 80,
    LIVE_SILENCE_MS = 300,
};

/* What is left out is 0, and that is right wherever nothing else is said. */
typedef struct {
    const live_channel *says;
    const live_number *takes;
    uint8_t channels, numbers; /* so many of each; either may be 0 */
    bool text;                 /* it takes orders in words as well, see live_get() */
    bool look_only;            /* no order is ever taken, whoever holds what */
    uint8_t at_once; /* so many bytes `put` takes without waiting when the line is idle: 2 of a CH32V003 or an STM32F4,
                        8 of an STM32G4, 32 of an RP2350, 128 of an ESP32-C3, 64 of USB; not 0 */
    uint16_t silence_ms; /* 0: LIVE_SILENCE_MS. Another one is at least 200, for a sign comes every 100 */
    uint8_t *room;
    size_t bytes;  /* of it: LIVE_LEAST_ROOM, and two rows, 4 for each channel and 9 */
    uint32_t baud; /* of the serial line; 0 for USB */
    void (*put)(void *to, const uint8_t *bytes, size_t n);
    void *to;
} live_setup;

/* For live.c alone */
typedef struct {
    live_setup is;
    uint32_t byte_ns, rest_ns, sent_us, said_ms, alive_ms, lost;
    uint16_t size, first, used;
    uint16_t sum;             /* of the frame that goes into the room */
    uint8_t rows, introduced; /* of who this is: 0 nothing yet, then a channel more each time */
    uint16_t limits;          /* a bit for each number whose limits are to be told */
    uint8_t length, left, order_length, order_read, last;
    uint8_t press; /* number of the one that the last sign was of */
    bool fresh, damaged, zero, alive, late, tells_late, tells_heard, has_last, answers, taken;
    uint8_t in[LIVE_ORDER + 5];
    uint8_t order[LIVE_ORDER];
    uint16_t ordered; /* a bit for each of `values` that the program has not taken */
    int32_t values[LIVE_NUMBERS];
} live;

/* False, and nothing is ever said: too many channels or numbers, too little room, or no `put`. */
bool live_begin(live *l, const live_setup *is);

/* Every byte that comes. */
void live_byte(live *l, uint8_t byte);
/* Sends as much as the line takes now: the oftener it is called, the more gets through. */
void live_beat(live *l);

/* One value for each channel, all of this moment. False: no room, and they are left out. */
bool live_row(live *l, const int32_t *values);
/* What a person is to read. False: no room, or more than 64 bytes. */
bool live_text(live *l, const void *text, size_t n);

/* Whether number `which` of `takes` has been ordered since this was asked last; then it is in *value, between its
 * limits. Numbers of one order come at one moment. The next order is only taken when the program has asked for all of
 * them, so ask for each in every round. */
bool live_told(live *l, uint8_t which, int32_t *value);
/* The program has written other limits into `takes`, which is not const then: the computer gets to know them. An order
 * from before that is beyond them counts no more. */
void live_changed(live *l, uint8_t which);
/* Next byte of an order in words, or -1, with `text`. The computer gets to know that it has been taken; the next one
 * is only when all of it has been read. */
int live_get(live *l);
/* Whether somebody who may says what to do. */
bool live_ordered(live *l);
/* Rows and texts for which there was no room. */
uint32_t live_lost(const live *l);

#endif
