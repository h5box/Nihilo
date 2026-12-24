#include "bridge_adc_drv.h"

#define LONGEST_US 50 /* a pulse; after 60 the converter goes to sleep */
#define ASLEEP_US 70

void bridge_adc_init(bridge_adc *b, hal_pin sck, hal_pin dout) {
    b->sck = sck;
    b->dout = dout;
    hal_pin_mode(dout, HAL_IN);
    hal_pin_write(sck, false);
    hal_pin_mode(sck, HAL_OUT);
    bridge_adc_sleep(b);
    bridge_adc_wake(b);
}

bool bridge_adc_ready(const bridge_adc *b) {
    return !hal_pin_read(b->dout);
}

void bridge_adc_sleep(bridge_adc *b) {
    hal_pin_write(b->sck, true);
    hal_delay_us(ASLEEP_US);
}

void bridge_adc_wake(bridge_adc *b) {
    hal_pin_write(b->sck, false);
}

int bridge_adc_read(bridge_adc *b, bridge_adc_input next, int32_t *out) {
    if (!bridge_adc_ready(b))
        return HAL_ETIMEOUT;
    uint32_t bits = 0;
    bool late = false;
    for (int i = 0; i < 24 + (int)next; i++) {
        uint32_t rose = hal_micros();
        hal_pin_write(b->sck, true);
        hal_delay_us(1);
        if (i < 24)
            bits = bits << 1 | (uint32_t)hal_pin_read(b->dout);
        hal_pin_write(b->sck, false);
        late |= hal_micros() - rose > LONGEST_US;
        hal_delay_us(1);
    }
    if (late) {
        bridge_adc_sleep(b);
        bridge_adc_wake(b);
        return HAL_ELATE;
    }
    *out = (int32_t)(bits << 8) >> 8;
    return HAL_OK;
}
