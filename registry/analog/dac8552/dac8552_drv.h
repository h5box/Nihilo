/* Driver for the DAC8552 on any hal.h. It moves the three wires itself, so any pins will do. */
#ifndef DAC8552_DRV_H
#define DAC8552_DRV_H

#include "hal.h"

typedef struct {
    hal_pin sync, sclk, din;
} dac8552;

typedef enum { DAC8552_A, DAC8552_B } dac8552_output;
typedef enum { DAC8552_1K = 1, DAC8552_100K, DAC8552_OPEN } dac8552_rest;

/* Only the wires; the outputs stay as they are, 0 V after power-up. */
void dac8552_init(const dac8552 *d);
/* 65536 would be the voltage at VREF. */
void dac8552_set(const dac8552 *d, dac8552_output which, uint16_t code);
/* Both at the same moment. */
void dac8552_set_both(const dac8552 *d, uint16_t a, uint16_t b);
/* An output is off until it is set again, and has this resistance to ground. */
void dac8552_off(const dac8552 *d, dac8552_output which, dac8552_rest rest);

#endif
