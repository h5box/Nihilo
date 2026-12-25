/* hal_can.h - CAN controller, classic and FD. A transceiver joins it to the two wires.
 *
 * `mcu.can(net)` becomes BOARD_NET, made by HAL_CAN(tx, rx, unit). HAL_CAN_BUFFER received frames
 * wait for hal_can_get(). One place in the program sends and one receives, each of them main() or
 * an interrupt.
 */
#ifndef HAL_CAN_H
#define HAL_CAN_H

#include "hal.h"
#ifndef HAL_HAS_CAN
#error "this chip has no CAN controller"
#endif

enum { HAL_EFULL = -7 }; /* no room now; later there may be */

typedef struct hal_can_frame {
    uint32_t id; /* 11 bits, or 29 if extended */
    bool extended;
    bool fd;        /* a frame of CAN FD, which can hold more than 8 bytes */
    bool fast;      /* with fd: the data go at the second rate */
    bool remote;    /* without fd: asks for the frame of this id and length, has no data itself */
    uint8_t length; /* 0..8, with fd also 12, 16, 20, 24, 32, 48 and 64 */
    uint8_t data[64];
} hal_can_frame;

/* Joins the bus with empty queues; nothing comes in before hal_can_accept(). `data_rate` is the
 * second rate of CAN FD; with 0 the bus is classic, and FD frames of others are errors. Bits are
 * read after 80 % of their length, as near as the clock allows, and those of the second rate later
 * by the delay of the transceiver while sending. HAL_ERANGE: the chip cannot make these rates to
 * 0.1 %, or has no FD; nothing has changed then. Until this has returned 0 once, hal_can_accept() and
 * hal_can_send() return HAL_EBUS, and hal_can_status() says HAL_CAN_OFF. */
int hal_can_init(hal_can bus, uint32_t bit_rate, uint32_t data_rate);
/* Lets in frames whose id equals `id` in every bit that is 1 in `mask`; a mask of 0 takes all of
 * this length of id. Every call adds a filter; some chips leave the bus for a moment to do so.
 * HAL_EFULL: there are no more; every chip has one at least. */
int hal_can_accept(hal_can bus, uint32_t id, uint32_t mask, bool extended);

/* Queues a frame and returns. Frames leave in this order, and each is repeated until somebody
 * acknowledges it. HAL_EFULL: the queue, 3 frames at least, is full. HAL_ERANGE: there is no such
 * frame, or not on this bus. HAL_EBUS: off the bus, see below. */
int hal_can_send(hal_can bus, const hal_can_frame *frame);
/* The oldest received frame; false if there is none. */
bool hal_can_get(hal_can bus, hal_can_frame *frame);

typedef enum {
    HAL_CAN_ACTIVE,
    HAL_CAN_PASSIVE, /* a counter is above 127: still talks, but cannot stop frames of others */
    HAL_CAN_OFF,     /* more than 255 errors while sending: takes no part */
} hal_can_state;

typedef struct hal_can_health {
    hal_can_state state;
    uint16_t send_errors, receive_errors; /* the counters of the standard; good frames lower them */
    uint32_t lost;                        /* received frames that found no room */
    uint32_t times_off;                   /* since hal_can_init(): how often it has gone off the bus */
} hal_can_health;

/* A chip that is off comes back by itself after 128 times 11 recessive bits, 1.4 ms at 1 Mbit/s at
 * the earliest, with both counters at 0. The frames that waited are gone, so that no command from
 * before the trouble arrives after it. Who looks less often than that finds a chip that is well
 * again: `times_off` tells. */
hal_can_health hal_can_status(hal_can bus);

#endif
