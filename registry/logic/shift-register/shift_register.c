#include "shift_register.h"

/* Long enough for every pulse and set-up time down to 2 V. */
#define STEP_US 1

static void pulse(hal_pin pin, bool level) {
    hal_pin_write(pin, level);
    hal_delay_us(STEP_US);
    hal_pin_write(pin, !level);
    hal_delay_us(STEP_US);
}

void shift_out_init(const shift_out *chain) {
    hal_pin_write(chain->data, false);
    hal_pin_write(chain->clock, false);
    hal_pin_write(chain->latch, false);
    hal_pin_mode(chain->data, HAL_OUT);
    hal_pin_mode(chain->clock, HAL_OUT);
    hal_pin_mode(chain->latch, HAL_OUT);
}

void shift_out_write(const shift_out *chain, const uint8_t *bytes, int count) {
    /* What goes in first ends up farthest away. */
    for (int i = count - 1; i >= 0; i--) {
        for (int bit = 7; bit >= 0; bit--) {
            hal_pin_write(chain->data, bytes[i] >> bit & 1);
            pulse(chain->clock, true);
        }
    }
    pulse(chain->latch, true);
}

void shift_in_init(const shift_in *chain) {
    hal_pin_write(chain->load, true);
    hal_pin_write(chain->clock, false);
    hal_pin_mode(chain->load, HAL_OUT);
    hal_pin_mode(chain->clock, HAL_OUT);
    hal_pin_mode(chain->data, HAL_IN);
}

void shift_in_read(const shift_in *chain, uint8_t *bytes, int count) {
    pulse(chain->load, false);
    for (int i = 0; i < count; i++) {
        unsigned byte = 0;
        for (int bit = 0; bit < 8; bit++) {
            byte = byte << 1 | hal_pin_read(chain->data);
            pulse(chain->clock, true);
        }
        bytes[i] = (uint8_t)byte;
    }
}
