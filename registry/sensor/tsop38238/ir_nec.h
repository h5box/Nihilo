/* Keys of a remote control that sends the NEC code, from the output of an infrared receiver.
 *
 *     mcu.in(ir) -- receiver.OUT                    in the hardware source
 *
 *     static ir_nec ir;                             all zero to begin with
 *     hal_pin_mode(BOARD_IR, HAL_IN);
 *     for (;;) {
 *         ir_key k;
 *         if (ir_nec_poll(&ir, BOARD_IR, &k) && !k.held)
 *             ...
 *     }
 */
#ifndef IR_NEC_H
#define IR_NEC_H

#include "hal.h"

typedef struct {
    uint32_t last, bits, came; /* microseconds: of the last burst, and of the last key */
    uint8_t count, key;
    uint16_t address;
    bool low, begun, known;
} ir_nec;

typedef struct {
    uint16_t address; /* below 256, or 16 bits of a remote control that does not repeat them inverted */
    uint8_t key;
    bool held; /* the same as before, again each 108 ms */
} ir_key;

/* Looks at the pin; true if a key has come. Has to be called at least each 0.4 ms while a remote control
 * sends, or bursts are missed, and that key with them. What is wrong in itself is never given out. */
bool ir_nec_poll(ir_nec *ir, hal_pin pin, ir_key *key);
/* The same for whoever watches the pin in another way: `low` is its level at `micros`. */
bool ir_nec_feed(ir_nec *ir, bool low, uint32_t micros, ir_key *key);

#endif
