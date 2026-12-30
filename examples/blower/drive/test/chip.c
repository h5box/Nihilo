/* chip.c - when the converters of the AT32M412 have seen each current: asked from its own driver, which runs here on a
 * few registers of memory. If the clock, the sampling time or a pin changes, this changes with them.
 *
 * hal_motor.c is taken in as a whole, for what it has decided stands in its variable `m` and nowhere else. */
#include <mcu/stm32f4/fw/hal_motor.c>

#include "chip.h"

#include <stdio.h>
#include <stdlib.h>

/* As in hw/main.nhl, and in the order of the setup in fw/main.c: C, B and A, then the supply */
static const hal_motor BRIDGE = HAL_BRIDGE(PA8, PA11, PA9, PA12, PA10, PB6, TMR1);
static const hal_motor_setup SETUP = {
    .pwm_hertz = 30000,
    .dead_time_ns = 200,
    .currents = 3,
    .inputs = 1,
    .current = {HAL_ADC(PA2, 2), HAL_ADC(PA1, 1), HAL_ADC(PA0, 0)},
    .input = {HAL_ADC(PB1, 9)},
    .trip = HAL_PIN(PA15),
};

static struct {
    uint32_t address, value;
} registers[200];

static uint32_t *at(uint32_t address) {
    for (uint32_t i = 0; i < COUNT(registers); i++) {
        if (!registers[i].address)
            registers[i].address = address;
        if (registers[i].address == address)
            return &registers[i].value;
    }
    fputs("chip.c: more registers than it has room for\n", stderr);
    exit(2);
}

uint32_t io_get(uint32_t address) {
    /* The converters are at work already: nobody here would tell adc_on() that they are ready. */
    return *at(address) | (address == RCC_APB2ENR ? ADC_CLOCKS : 0);
}
void io_put(uint32_t address, uint32_t value) {
    *at(address) = value;
}
void io_put8(uint32_t address, uint32_t value) {
    *at(address) = value;
}
uint32_t io_irq_off(void) {
    return 0;
}
void io_irq_restore(uint32_t old) {
    (void)old;
}
void io_barrier(void) {}
void io_give_up(void) {
    exit(2);
}
bool turns(uint32_t address, uint32_t mask, uint32_t value, uint32_t us) {
    (void)address, (void)mask, (void)value, (void)us;
    return true;
}
uint32_t ticks(void) {
    return 0;
}
uint32_t timer_fresh(uint8_t timer) {
    (void)timer;
    return 0x40010000u;
}
void pin_signal(hal_signal to, int output, int pull) {
    (void)to, (void)output, (void)pull;
}
void hal_pin_mode(hal_pin pin, hal_mode mode) {
    (void)pin, (void)mode;
}
bool hal_pin_read(hal_pin pin) {
    (void)pin;
    return true;
}
void hal_delay_us(uint32_t us) {
    (void)us;
}

void chip_sees(double until[3]) {
    /* Behind the sample come 12.5 clocks for the bits (RM 18.4.2.3). */
    const double bits = 12.5 * ADC_DIVIDER;
    double busy[COUNT(converter)];
    if (hal_motor_init(BRIDGE, &SETUP, NULL, NULL) != HAL_OK) {
        fputs("chip.c: the driver does not take this setup\n", stderr);
        exit(2);
    }
    for (uint32_t k = 0; k < COUNT(converter); k++)
        busy[k] = ADC_LATENCY_CYCLES;
    /* A converter takes what it has in the order of its registers. */
    for (uint32_t rank = 1; rank <= 4; rank++)
        for (uint32_t k = 0; k < COUNT(converter); k++)
            for (uint32_t i = 0; i < m.count; i++) {
                if (m.from[i] != ADC_JDR(converter[k], rank))
                    continue;
                busy[k] += i < m.currents ? ADC_CURRENT_CYCLES : ADC_INPUT_CYCLES;
                if (i < m.currents)
                    until[i] = (busy[k] - bits) / HERTZ;
            }
}
