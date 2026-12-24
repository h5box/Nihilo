/* What examples/joint24 needs to have a black box: looked at once in a millisecond by main(), which also hears the
 * frames, and given out over the bus. The words of a person at a terminal are frames here, as `candump` writes them:
 * whoever sends 7F0#626F78, "box", gets the box in frames of 7F1. */
#ifndef JOINT_BOX_H
#define JOINT_BOX_H

#include "black_box.h"

enum { STATE, FAULT, BUS, AMPS, VOLTS_Q, VOLTS_D, SPEED, BOARD, HOUSING, HUB, SEEN };
static const box_channel CHANNELS[SEEN] = {
    [STATE] = {"state", "", BOX_STATE, 1, 0},
    [FAULT] = {"fault", "", BOX_STATE, 1, 0},
    [BUS] = {"bus", "V", BOX_MEASURED, 1000, 100},
    [AMPS] = {"amps-q", "A", BOX_MEASURED, 1000, 150},
    [VOLTS_Q] = {"volts-q", "V", BOX_MEASURED, 1000, 40},
    [VOLTS_D] = {"volts-d", "V", BOX_MEASURED, 1000, 40},
    [SPEED] = {"speed", "rad/s", BOX_MEASURED, 1000, 200},
    [BOARD] = {"board", "C", BOX_MEASURED, 100, 50},
    [HOUSING] = {"motor", "C", BOX_MEASURED, 100, 50},
    [HUB] = {"hub", "", BOX_COMMAND, 1, 0},
};
BOX_ROOM(room, BOX_WORDS(SEEN, 500));
static black_box box;

static void box_look(void) {
    static uint32_t looked;
    uint32_t ms = hal_millis();
    if (ms == looked) {
        return;
    }
    looked = ms;
    box_note(&box, STATE, the_joint.state);
    box_note(&box, FAULT, the_joint.fault);
    box_note(&box, BUS, (int32_t)(the_joint.bus * 1000));
    box_note(&box, AMPS, (int32_t)(the_joint.amps.q * 1000));
    box_note(&box, VOLTS_Q, (int32_t)(the_joint.volts.q * 1000));
    box_note(&box, VOLTS_D, (int32_t)(the_joint.volts.d * 1000));
    box_note(&box, SPEED, (int32_t)(the_joint.speed * 1000));
    box_note(&box, BOARD, (int32_t)(the_joint.board_c * 100));
    box_note(&box, HOUSING, (int32_t)(the_joint.motor_c * 100));
}

static hal_can_frame page = {.id = 0x7f1, .fd = true, .fast = true, .length = 64};
static unsigned filled;

static void box_put(void *to, const char *text, size_t n) {
    (void)to;
    for (size_t i = 0; i < n; i++) {
        page.data[filled++] = (uint8_t)text[i];
        if (filled == 64) {
            while (hal_can_send(BOARD_NET, &page) != HAL_OK) {
                hal_idle();
            }
            filled = 0;
        }
    }
}

/* True if the frame was only for the box. */
static bool box_hear(const hal_can_frame *f) {
    static const char HEX[] = "0123456789ABCDEF";
    char text[6 + 2 * 64];
    size_t n = 0;
    for (int i = 8; i >= 0; i -= 4) {
        text[n++] = HEX[f->id >> i & 15];
    }
    text[n++] = '#';
    if (f->fd) {
        text[n++] = '#';
        text[n++] = f->fast ? '1' : '0';
    }
    for (int i = 0; i < f->length; i++) {
        text[n++] = HEX[f->data[i] >> 4];
        text[n++] = HEX[f->data[i] & 15];
    }
    box_text(&box, HUB, text, n);
    if (f->id != 0x7f0) {
        return false;
    }
    box_print(&box, BOARD_NAME, "7F0#626F78", box_put, 0);
    /* Ends of lines do not count, so they fill the last frame. */
    while (filled) {
        box_put(0, "\n", 1);
    }
    return true;
}

#endif
