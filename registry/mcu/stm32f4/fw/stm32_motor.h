/* stm32_motor.h - what hal_motor.c has to know of an STM32F4. RM is RM0090 Rev 23, DS the datasheet DS8626 Rev 12. */
#ifndef STM32_MOTOR_H
#define STM32_MOTOR_H

#define MOTOR_TIMER HAL_TIM1
#define MOTOR_TRIGGER 1u /* RM table 70 */
#define SAMPLE_CURRENT SAMPLE_15
#define SAMPLE_INPUT SAMPLE_28

/* DS table 9 */
static const trip_input trips[] = {
    {HAL_SIGNAL(PA6, TIM1_BKIN), TIM_BKE, TIM_BKP, TIM_BIF},
    {HAL_SIGNAL(PB12, TIM1_BKIN), TIM_BKE, TIM_BKP, TIM_BIF},
};

static const uint32_t converter[] = {ADC1, ADC2, ADC3};

/* Each converter takes one current, the third if there are three and one of them is on a pin that ADC3 reaches;
 * otherwise w follows u. Then each further input goes to the one that is ready first. */
static bool plan(wiring *w) {
    uint32_t time[3] = {0, 0, 0}, last = 0;
    int third = -1;
    if (w->gain || w->over)
        return false; /* it has no amplifiers and no comparators */
    for (uint32_t i = 0; i < w->count; i++)
        if (adc_channel(w->pins[i]) < 0)
            return false;
        else if (i < w->currents && w->currents == 3 && adc_reaches(ADC3, w->pins[i]))
            third = (int)i;
    for (uint32_t i = 0, next = 0; i < w->currents; i++)
        w->by[i] = (int)i == third ? 2 : (uint8_t)(next++ & 1);
    for (uint32_t i = 0; i < w->count; i++) {
        if (i >= w->currents) {
            w->by[i] = time[1] < time[0];
            if (adc_reaches(ADC3, w->pins[i]) && time[2] < time[w->by[i]])
                w->by[i] = 2;
        }
        time[w->by[i]] += i < w->currents ? ADC_CURRENT_CYCLES : ADC_INPUT_CYCLES;
    }
    for (uint32_t k = 1; k < 3; k++)
        if (time[k] > time[last])
            last = k;
    w->last = converter[last];
    w->cycles = time[last];
    return true;
}

static uint32_t channel_of(const wiring *w, uint32_t i) {
    return (uint32_t)adc_channel(w->pins[i]);
}

static void amplifiers_on(const wiring *w) {
    (void)w;
}

static bool watch(const wiring *w, float volts, uint32_t *watching) {
    (void)w, (void)volts, (void)watching;
    return false;
}

static uint32_t also_breaks(uint32_t tim, uint32_t watching, uint32_t protect) {
    (void)tim, (void)watching;
    return protect;
}

static bool over_now(uint32_t watching) {
    (void)watching;
    return false;
}

#endif
