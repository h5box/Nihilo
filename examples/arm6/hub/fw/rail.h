/* rail.h - the switch before joints and servos: when it may close, and whether it still opens.
 *
 * It knows no pins and no clock. The line of the stop opens the switch by itself, and so does the monitor when more
 * flows than it was told; this decides whether it may close again. */
#ifndef RAIL_H
#define RAIL_H

#include <stdbool.h>
#include <stdint.h>

typedef enum {
    RAIL_OPEN,    /* by the stop, or not closed yet */
    RAIL_CLOSING, /* the monitor allows less while the capacitors fill */
    RAIL_CLOSED,
    RAIL_SHORTED, /* the monitor has opened it: until rail_clear() */
    RAIL_STUCK,   /* told to open, and the voltage behind it stays */
    RAIL_BLIND,   /* nobody measures: it does not close */
} rail_state;

/* What the board sees. */
typedef struct {
    bool chain;   /* the line of the stop is closed */
    bool known;   /* the monitor answers, so `out_mv` is true and a short would open the switch */
    bool tripped; /* the monitor holds the switch open */
    int32_t in_mv, out_mv;
} rail_sight;

typedef struct {
    rail_state state;
    uint32_t since; /* ticks in this state */
    bool fell;      /* the voltage behind it has been gone since it was told to open */
} rail;

/* 500 times a second. Whether the switch shall be closed now. */
bool rail_tick(rail *r, const rail_sight *see);
/* Whether the monitor shall take the higher limit. */
bool rail_is_up(const rail *r);
/* After a short: it may be tried again. */
void rail_clear(rail *r);

#endif
