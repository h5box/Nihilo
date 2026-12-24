/* Driver for load cell converters like the HX711 on any hal.h. With PD_SCK and DOUT wired to
 * `mcu.out(cell_sck)` and `mcu.in(cell_dout)`:
 *
 *     static bridge_adc cell;
 *     bridge_adc_init(&cell, BOARD_CELL_SCK, BOARD_CELL_DOUT);
 *     for (;;) {
 *         int32_t value;
 *         if (bridge_adc_ready(&cell) && bridge_adc_read(&cell, BRIDGE_A_128, &value) == HAL_OK)
 *             ...
 *     }
 */
#ifndef BRIDGE_ADC_DRV_H
#define BRIDGE_ADC_DRV_H

#include "hal.h"

/* Input and gain of the next result. A change costs four of them: 400 ms, or 50 ms with RATE high. */
typedef enum { BRIDGE_A_128 = 1, BRIDGE_B_32 = 2, BRIDGE_A_64 = 3 } bridge_adc_input;

typedef struct {
    hal_pin sck, dout;
} bridge_adc;

/* The first result comes from channel A with a gain of 128, whatever was measured before. */
void bridge_adc_init(bridge_adc *b, hal_pin sck, hal_pin dout);

bool bridge_adc_ready(const bridge_adc *b);

/* Fetches a result that is ready and says what to measure next. +-8388608 stand for half of AVDD
 * divided by the gain. HAL_ETIMEOUT if none is ready. HAL_ELATE if an interrupt made a pulse so long
 * that the converter may have switched itself off: it has been started again then, and the next
 * result is from channel A with a gain of 128. */
int bridge_adc_read(bridge_adc *b, bridge_adc_input next, int32_t *out);

/* Below 1 uA until bridge_adc_wake(). */
void bridge_adc_sleep(bridge_adc *b);
void bridge_adc_wake(bridge_adc *b);

#endif
