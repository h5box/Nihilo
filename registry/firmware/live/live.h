/* live.h - a device on the table that says how it is, and hears what to do, over the cable to a computer.
 *
 * `nihilo dev --device` shows it beside the simulated one, by the names that the program gives here.
 *
 *     static const live_channel SAID[] = {{"volts VSENSE", "V", 1000}, {"angle pivot", "rad", 10000}};
 *     static uint8_t room[128];
 *     static live on_cable;
 *     static void put(void *to, const uint8_t *bytes, size_t n) { (void)to; hal_uart_write(BOARD_SERIAL, bytes, n); }
 *
 *     live_begin(&on_cable, SAID, 2, room, sizeof room, 115200, 2, put, 0);
 *     for (;;) {
 *         while ((c = hal_uart_get(BOARD_SERIAL)) >= 0)
 *             live_byte(&on_cable, (uint8_t)c);
 *         live_beat(&on_cable);
 *         if (!live_ordered(&on_cable))
 *             let_go();                       nobody holds the button any more: what `safe` of the joints says
 *         ...
 *         live_row(&on_cable, (int32_t[]){supply_mv, angle});
 *     }
 *
 * What is ordered counts only while a person at the computer holds a button and the cable is whole: 0.3 s after the
 * last sign of that live_ordered() is false, or after `silence_ms` if the machine needs another time. It stays false
 * until the button has been let go and pressed once more, also if the signs go on, and the computer is told that the
 * machine has stopped by itself. This is no emergency stop, which has a wire of its own.
 *
 * Through a network instead of a cable: `look_only` = true. Whoever is in the network can read then what the device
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

enum {
    LIVE_CHANNELS = 30,
    LIVE_ORDER = 64, /* bytes of one order */
    LIVE_LEAST_ROOM = 72,
    LIVE_SILENCE_MS = 300,
};

typedef struct {
    const live_channel *channels;
    const char *unit; /* live_takes() */
    int32_t least, most;
    void (*put)(void *to, const uint8_t *bytes, size_t n);
    void *to;
    uint8_t *room;
    uint16_t silence_ms; /* set it after live_begin() if 300 are not right; at least 200, for a sign comes every 100 */
    uint32_t byte_ns, rest_ns, sent_us, said_ms, alive_ms, lost;
    uint16_t size, first, used;
    uint16_t sum; /* of the frame that goes into the room */
    uint8_t count, at_once, rows;
    uint8_t says; /* what is told next of who this is: 0 all, then the channels, then what it takes */
    uint8_t length, left, order_length, order_read, last;
    bool look_only; /* set it after live_begin(): no order is ever taken, whoever holds what */
    uint8_t press;  /* number of the one that the last sign was of */
    bool fresh, damaged, zero, alive, late, tells_late, has_last, answers, taken;
    uint8_t in[LIVE_ORDER + 5];
    uint8_t order[LIVE_ORDER];
} live;

/* `baud`: of the serial line; 0 for USB. `at_once`: so many bytes `put` takes without waiting when the line is idle: 2
 * of a CH32V003 or an STM32F4, 8 of an STM32G4, 32 of an RP2350, 128 of an ESP32-C3, 64 of USB. False, and nothing is
 * ever said: more than LIVE_CHANNELS, or less room than LIVE_LEAST_ROOM and than two rows, 4 bytes for each channel
 * and 9. */
bool live_begin(live *l, const live_channel *channels, uint8_t count, uint8_t *room, size_t bytes, uint32_t baud,
                uint8_t at_once, void (*put)(void *to, const uint8_t *bytes, size_t n), void *to);

/* Every byte that comes. */
void live_byte(live *l, uint8_t byte);
/* Sends as much as the line takes now: the oftener it is called, the more gets through. */
void live_beat(live *l);

/* One value for each channel, all of this moment. False: no room, and they are left out. */
bool live_row(live *l, const int32_t *values);
/* What a person is to read. False: no room, or more than 64 bytes. */
bool live_text(live *l, const void *text, size_t n);

/* Next byte of an order, or -1. The computer gets to know that it has been taken; the next one is only when all of it
 * has been read. */
int live_get(live *l);
/* An order is a number from `least` to `most`, in `unit`, at most 16 characters: the page says so, and the computer
 * sends no other number. What is no number goes on as before. It may change while the program runs. The program looks
 * all the same whether a number is one that it may do: this is the second look, not the first. */
void live_takes(live *l, const char *unit, int32_t least, int32_t most);
/* Whether somebody who may says what to do. */
bool live_ordered(live *l);
/* Rows and texts for which there was no room. */
uint32_t live_lost(const live *l);

#endif
