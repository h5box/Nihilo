/* bus_update.h - the hub's half of bus_loader.h: brings other programs to the boards on a CAN FD bus.
 *
 * `image` is what `nihilo firmware` has made for the board, all of it, or without the loader in front.
 *
 *     bus_update job;
 *     int state = bus_update_begin(&job, BOARD_BUS, serial, image, bytes);
 *     while (!state) {
 *         hal_can_frame f;
 *         while (hal_can_get(BOARD_BUS, &f))
 *             bus_update_heard(&job, &f);
 *         state = bus_update_step(&job);
 *     }
 *
 * The hub needs a controller for CAN FD. 58 KiB take less than 3 seconds at 1 and 5 Mbit/s. Where the bus or the supply
 * of the board fails, it goes on by itself as soon as the board answers again.
 */
#ifndef BUS_UPDATE_H
#define BUS_UPDATE_H

#include "bus_loader_wire.h"

typedef struct bus_update {
    hal_can bus;
    uint32_t serial;
    const uint8_t *image;
    uint32_t bytes, there, crc; /* `there` without the last ones, which are erased flash */
    uint8_t phase;
    bool asked;           /* in this phase */
    uint32_t next, until; /* bytes that the board has asked for, and to where they have been sent */
    uint32_t sent, heard; /* ms: when it was asked last, and when it has answered last */
    int result;
} bus_update;

/* HAL_EDATA: this is no image of a program with a loader. */
int bus_update_begin(bus_update *u, hal_can bus, uint32_t serial, const uint8_t *image, uint32_t bytes);
/* False if the frame is not about this update. */
bool bus_update_heard(bus_update *u, const hal_can_frame *frame);
/* 0: goes on. 1: the new program runs and has answered. HAL_ERANGE: the image is for another board or chip, or too
 * large, or the loader of the board speaks another protocol, which its STATUS names. HAL_EDATA: it is damaged.
 * HAL_EBUS: the board's flash is worn out. HAL_ETIMEOUT: nobody has answered for 10 seconds. */
int bus_update_step(bus_update *u);

/* Asks everybody on the bus; each board answers with a frame that bus_update_status() reads. */
int bus_update_ask(hal_can bus);
/* False if the frame is not a STATUS. */
bool bus_update_status(const hal_can_frame *frame, uint32_t *serial, loader_status *status);

#endif
