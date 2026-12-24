/* pwm.c - outputs with pulses of variable width, by the LED PWM controller (TRM chapter 32). */
#include "hal.h"
#include "irq.h"

enum { TIMERS = 4, CHANNELS = 6, MOST_BITS = 13 };

static struct {
    uint32_t hertz;
    uint8_t bits; /* of its counter */
} timers[TIMERS];
static struct {
    uint16_t permille;
    uint8_t timer;
    bool used;
} channels[CHANNELS];

/* From the next period on, TRM 32.3.3. CONF1 is about fading, and these are the values with
 * which one step of 0 is all that comes of it. */
static void set_duty(int n) {
    uint32_t whole = 1u << timers[channels[n].timer].bits;
    LEDC_HPOINT(n) = 0;
    LEDC_DUTY(n) = (whole * channels[n].permille + 500) / 1000 << 4;
    LEDC_CONF1(n) = DUTY_START | DUTY_INC | DUTY_NUM_1 | DUTY_CYCLE_1;
    LEDC_CONF0(n) = channels[n].timer | SIG_OUT_EN | PARA_UP;
}

static void set_frequency(int n, uint32_t hertz) {
    /* The longest counter whose clock is at least one period of the 80 MHz */
    int bits = MOST_BITS;
    while (bits > 1 && hertz > 80000000u >> bits)
        bits--;
    uint32_t steps = hertz << bits;
    timers[n].hertz = hertz;
    timers[n].bits = (uint8_t)bits;
    /* The other fields are 0: neither paused nor in reset. */
    LEDC_TIMER_CONF(n) = (uint32_t)((80000000ull * 256 + steps / 2) / steps) << 4 | (uint32_t)bits | TIMER_PARA_UP;
}

void hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t duty_permille) {
    static bool on;
    int n = out.channel;
    if (n >= CHANNELS || out.timer >= TIMERS)
        return;
    if (!on) {
        hal_unit_on(PERIP_LEDC);
        LEDC_CONF = APB_CLK_SEL;
        on = true;
    }
    if (!hertz)
        duty_permille = 0;
    /* If nobody has said one yet, a high one: the next frequency waits until a period of this is over. */
    if (!hertz)
        hertz = timers[out.timer].hertz ? timers[out.timer].hertz : 10000;
    hertz = hertz < 10 ? 10 : hertz > 5000000 ? 5000000 : hertz;
    channels[n].permille = (uint16_t)(duty_permille > 1000 ? 1000 : duty_permille);
    channels[n].timer = out.timer;
    uint32_t before = hal_irq_off();
    if (hertz != timers[out.timer].hertz) {
        set_frequency(out.timer, hertz);
        for (int other = 0; other < CHANNELS; other++)
            if (channels[other].used && channels[other].timer == out.timer)
                set_duty(other);
    }
    set_duty(n);
    hal_irq_on(before);
    if (!channels[n].used)
        hal_pin_output(out.pin, SIGNAL_LEDC + n);
    channels[n].used = true;
}

void pwm_begin(hal_pwm out) {
    if (out.channel < CHANNELS && !channels[out.channel].used)
        hal_pwm_set(out, 0, 0);
}
