/* pack.h - the three cells: what the monitor says about them, and what it may let through. */
#ifndef PACK_H
#define PACK_H

#include <stdbool.h>
#include <stdint.h>

enum {
    CELLS = 3,
    LEAST_MV = 2800, /* of a cell: there the monitor opens the switch by itself, after 4 s */
    MOST_MV = 4250,  /* and there it takes the charger away, after 2 s */
};

typedef enum {
    PACK_GOOD,
    PACK_SILENT, /* the monitor does not answer: the pack has less than 6 V, or its wires are exchanged */
    PACK_WIRES,  /* a cell reads what no cell can have: a wire is loose, or a cell is the wrong way round */
    PACK_OPENED, /* too much current or a short circuit: the monitor has opened the switch */
    PACK_EMPTY,  /* it has opened it because of an empty cell; the numbers are there */
} pack_trouble;

typedef struct {
    bool known;           /* the monitor has measured since it woke up */
    uint16_t cell[CELLS]; /* mV, from the minus of the pack up */
    uint16_t low, high;   /* mV, the lowest and the highest of them */
    uint16_t sum;         /* mV */
    int32_t gives_ma;     /* out of the pack; less than 0 while it is charged */
    uint32_t ohms;        /* of the thermistor at the cells */
} pack_state;
extern pack_state pack;

/* Boots the monitor and gives it its limits; the way to the motor board and that from the charger stay open. The first
 * numbers come within 300 ms. */
pack_trouble pack_wake(void);
/* Whether the monitor has measured everything once more since this was last true. True too if it does not answer: then
 * pack_look() says so. */
bool pack_has_news(void);
/* Reads all numbers, or leaves the last ones where the new ones cannot be right yet. There are new ones every 250 ms.
 */
pack_trouble pack_look(void);

/* Closes the way to the motor board, or that from the charger. False: the monitor does not answer. */
bool pack_connect(bool motor, bool charger);

/* Whether something that is no short circuit hangs behind the switch: lifts it with 5 mA. A sound motor board needs 50
 * ms for it, or none if it ran a moment ago; to say no takes 0.3 s. */
bool pack_may_connect(void);

/* Whether each wire of the pack is where it belongs. A loose one between two cells reads like a good one, as the inputs
 * beside it hold it in their middle; so the monitor loads the lowest cell for a moment, then the highest. Called once
 * after every pack_look() until it no longer says PACK_TESTS, 1.3 s. */
typedef enum { PACK_TESTS, PACK_SOUND, PACK_LOOSE } pack_wires;
void pack_test_begin(void);
pack_wires pack_test(void);
/* What came out of the last test, unless a pack_look() has found something else since. */
bool pack_is_sound(void);

/* Lets the highest cell give away what it has more than the lowest, or stops that. */
void pack_balance(bool on);
bool pack_is_even(void);

/* What the lowest cell would have without a load, mV. */
uint16_t pack_rest(void);
/* How full it is, 1 to 5 fifths, by the curve of the cell. */
uint8_t pack_fifths(void);

/* Whether the cells are neither too cold nor too warm for a charge, 0 to 45 C, or for a run, 60 C at most. What has not
 * begun yet has to wait for 3 K more. */
bool pack_may_charge(bool begun);
bool pack_may_run(bool begun);

/* From now on nothing of the monitor takes more than leakage. */
void pack_sleep(void);

#endif
