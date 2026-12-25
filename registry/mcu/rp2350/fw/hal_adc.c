/* hal_adc.c - hal_adc_read() for the RP2350 (DS 12.4). */
#include "rp2350.h"

#define EN BIT(0)
#define START_ONCE BIT(2)
#define READY BIT(8)

uint16_t hal_adc_read(hal_adc in) {
    if (io_get(RESETS_RESET) & BIT(RESET_ADC)) {
        block_on(RESET_ADC);
        io_put(ADC_CS, EN);
        if (!turns(ADC_CS, READY, READY, 1000))
            io_give_up();
    }
    /* A pin that did something else until now needs a moment. */
    if ((io_get(IO_CTRL(in.pin)) & 31) != 31) {
        hal_pin_mode(in.pin, HAL_ANALOG);
        hal_delay_us(10);
    }
    io_put(ADC_CS, EN | START_ONCE | (in.pin - 26u) << 12);
    if (!turns(ADC_CS, READY, READY, 1000))
        io_give_up();
    return (uint16_t)(io_get(ADC_RESULT) * 65535 / 4095);
}
