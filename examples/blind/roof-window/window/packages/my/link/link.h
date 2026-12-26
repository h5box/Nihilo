/* The talk of the two boxes, half duplex over RS-485, 38400 baud, 8N1.
 *
 * The box on the wall asks ten times a second:   LINK_ASK    order  check
 * The box at the window answers at once:         LINK_ANSWER state  fault  angle(2)  amps  volts  check
 *
 * An order counts for LINK_LOST_MS and no longer, so a window whose wall is dead or whose wire is torn stands
 * still by itself. */
#ifndef LINK_H
#define LINK_H

#include "hal.h"

#define LINK_BAUD 38400
#define LINK_LOST_MS 300

#define LINK_ASK 0xa5
#define LINK_ANSWER 0x5a
#define LINK_ASK_BYTES 3
#define LINK_ANSWER_BYTES 8

/* Orders: two bits differ at least between any two of them. */
enum { LINK_STOP = 0x11, LINK_OPEN = 0x22, LINK_CLOSE = 0x44, LINK_SETUP = 0x88 };

/* What the window does. SHUT: it stands and lies on its frame, which it has felt. */
enum { LINK_STILL, LINK_OPENING, LINK_CLOSING, LINK_BACKING, LINK_SETTING_UP, LINK_SHUT };

/* What is wrong there. HAND to SAME stop it and go away with LINK_STOP, if their reason has gone. */
enum {
    LINK_FINE,
    LINK_HAND,   /* something was in the way while it closed; it has gone back */
    LINK_STUCK,  /* the motor pulls and the window does not open */
    LINK_BLIND,  /* the angle cannot be trusted: sensor or a wire of the motor */
    LINK_MAGNET, /* the magnets on the hinge are gone, loose, too far away, too near, or have turned */
    LINK_SAME,   /* as HAND, for the third time at the very same place: something solid, or the magnets have turned */
    LINK_UNSET,  /* nobody has shown it yet where closed is */
    LINK_WEAK,   /* less than 16 V arrive */
};

typedef struct {
    uint8_t bytes[LINK_ANSWER_BYTES];
    uint8_t have;
} link_reader;

uint8_t link_check(const uint8_t *bytes, size_t n);
/* Takes one byte that has come; true when it completes a sound message that begins with `first`. */
bool link_take(link_reader *r, uint8_t byte, uint8_t first, uint8_t length);
/* Fills in the check of a message of n bytes, sends it and lets go of the wires. */
void link_send(hal_uart port, hal_pin talk, uint8_t *bytes, size_t n);

#endif
