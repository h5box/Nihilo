/* Driver for rotary encoders whose signal A changes between two detents, such as the Alps
 * EC11E with 36 detents and 18 pulses, on any hal.h. Signal B changes at the detents and may
 * have any level there, so only the changes of A are counted: one for each detent. With
 * `mcu.in(turn_a) -- knob.A`, `mcu.in(turn_b) -- knob.B` and `knob.C -- GND`:
 *
 *     static encoder_state knob;
 *     encoder_init(&knob, BOARD_TURN_A, BOARD_TURN_B);
 *     for (;;)
 *         volume += encoder_turned(&knob);
 *
 * Ask at least every 5 ms: nothing goes on in the background, and at a turn in a second a
 * detent takes 28 ms. */
#ifndef ENCODER_DRV_H
#define ENCODER_DRV_H

#include "hal.h"

/* What is in it is for the driver. */
typedef struct {
    uint32_t changed; /* when A has done so last */
    hal_pin a, b;
    bool seen;   /* A when it was looked at last */
    bool before; /* B at the last change of A */
    bool steady; /* A without the chatter */
} encoder_state;

/* Both signals get the pull-up of the processor: the knob joins them with ground. The contacts
 * want 1 mA, so put 3.3 kohm to 3.3 V beside it. */
void encoder_init(encoder_state *e, hal_pin a, hal_pin b);

/* 1 after a detent clockwise, -1 after one back, 0 if there was none since the last call. */
int encoder_turned(encoder_state *e);

#endif
