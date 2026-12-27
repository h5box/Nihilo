/* hal_motor.c - hal_motor.h for the STM32F4 and chips like it: a timer whose middle of the period triggers the
 * converters, which interrupt when all inputs are converted. RM is RM0090 Rev 23. */
#include "hal_motor.h"
#include <stm32.h>

enum { INPUTS = 7, OTHERS = 7 };

/* What is measured, and how */
typedef struct wiring {
    hal_pin pins[INPUTS];   /* the currents come first */
    hal_pin others[OTHERS]; /* those of the bridge and the trip input */
    uint32_t count, currents, gain;
    uint8_t by[INPUTS]; /* which of `converter` */
    uint8_t amp[3];     /* the amplifier of each current, if there is a gain */
    uint8_t over;       /* the currents that a comparator watches, a bit each */
    uint32_t last;      /* the converter that is ready later */
    uint32_t cycles;    /* until all are done */
} wiring;

/* A break input: its bits in BDTR, that among them for a high level, and its flag */
typedef struct trip_input {
    hal_signal at;
    uint32_t enable, high, flag;
} trip_input;

/* From the package of the chip: MOTOR_TIMER, the code MOTOR_TRIGGER of its TRGO, SAMPLE_CURRENT and SAMPLE_INPUT, the
 * lists `converter` and `trips`, and what it says about these:
 * who converts what; false if that cannot be done, */
static bool plan(wiring *w);
/* the channel that brings input i to its converter, */
static uint32_t channel_of(const wiring *w, uint32_t i);
/* and amplifiers, once the converters are free. */
static void amplifiers_on(const wiring *w);
/* For currents of `over`: comparators at so many volts above what the pins have now, which it adds to `watching`,
 * a bit each; false if a limit is too high, */
static bool watch(const wiring *w, float volts, uint32_t *watching);
/* these comparators as sources of the break in TIMx_BDTR, beside those that `protect` has, */
static uint32_t also_breaks(uint32_t tim, uint32_t watching, uint32_t protect);
/* and whether one of them trips now. */
static bool over_now(uint32_t watching);
#include <stm32_motor.h>

static struct {
    void (*step)(void *context, const hal_motor_sample *now);
    void *context;
    uint32_t tim, period; /* cycles */
    uint32_t steps;       /* of the timer in half a period */
    uint32_t last;        /* waits for its end: the converter that is ready later */
    uint32_t served;      /* ticks() at which the last sample that counted could be taken */
    uint32_t converts;    /* cycles from there until they are converted */
    uint32_t trips;       /* flags of the break input in use */
    uint32_t watching;    /* the comparators in use, a bit each */
    hal_pin trip;
    bool trip_high;
    bool called, late; /* the callback is under way; and has said its duties too late */
    uint8_t count, currents;
    uint32_t from[INPUTS]; /* registers in which currents and inputs arrive */
} m;

/* Code of a dead time of at least so many cycles, RM 17.4.18; -1 if there is none. */
static int32_t dead_time(uint32_t cycles) {
    if (cycles <= 127)
        return (int32_t)cycles;
    if (cycles <= 2 * 127)
        return (int32_t)(0x80 | ((cycles + 1) / 2 - 64));
    if (cycles <= 8 * 63)
        return (int32_t)(0xc0 | ((cycles + 7) / 8 - 32));
    if (cycles <= 16 * 63)
        return (int32_t)(0xe0 | ((cycles + 15) / 16 - 32));
    return -1;
}

static void arrange(const wiring *w) {
    for (uint32_t k = 0; k < COUNT(converter); k++) {
        uint32_t adc = converter[k], ranks = 0, sequence = 0;
        for (uint32_t i = 0; i < w->count; i++) {
            if (w->by[i] != k)
                continue;
            uint32_t channel = channel_of(w, i);
            adc_sampling(adc, channel, i < w->currents ? SAMPLE_CURRENT : SAMPLE_INPUT);
            /* RM 13.13.12: a sequence ends at the fourth place, wherever it begins. */
            sequence = sequence >> 5 | channel << 15;
            m.from[i] = ADC_JDR(adc, ++ranks);
            hal_pin_mode(w->pins[i], HAL_ANALOG);
        }
        io_put(ADC_SR(adc), ~JEOC);
        io_put(ADC_CR1(adc), SCAN | (adc == m.last ? JEOCIE : 0));
        if (ranks) {
            io_put(ADC_JSQR(adc), (ranks - 1) << 20 | sequence);
            io_change(ADC_CR2(adc), 0x3fu << 16, 1u << 20 | MOTOR_TRIGGER << 16); /* at its rising edge */
        }
    }
}

/* What is under way ends by itself. */
static void stop_converters(void) {
    for (uint32_t k = 0; k < COUNT(converter); k++) {
        io_clear(ADC_CR1(converter[k]), JEOCIE);
        io_clear(ADC_CR2(converter[k]), 0x3fu << 16);
    }
    hal_delay_us(4 * ADC_INPUT_CYCLES / PER_US + 1);
}

int hal_motor_init(hal_motor motor, const hal_motor_setup *setup,
                   void (*step)(void *context, const hal_motor_sample *now), void *context) {
    wiring w = {.currents = setup->currents, .gain = setup->gain > 1 ? setup->gain : 0, .over = setup->over};
    if (motor.timer != MOTOR_TIMER)
        return HAL_ERANGE;
    if (setup->currents < 2 || setup->currents > 3 || setup->inputs > 4 || !setup->pwm_hertz)
        return HAL_ERANGE;
    for (int i = 0; i < setup->currents; i++)
        w.pins[w.count++] = setup->current[i].pin;
    for (int i = 0; i < setup->inputs; i++)
        w.pins[w.count++] = setup->input[i].pin;
    for (int i = 0; i < 6; i++)
        w.others[i] = motor.out[i].pin;
    w.others[6] = setup->trip;
    if (w.over && (w.over >> w.currents || !(setup->over_volts > 0)))
        return HAL_ERANGE;

    int trip = -1;
    for (int i = 0; i < (int)COUNT(trips); i++)
        if (trips[i].at.pin == setup->trip)
            trip = i;
    if (trip < 0 && setup->trip != HAL_NO_PIN)
        return HAL_ERANGE;

    uint32_t steps = (HERTZ + setup->pwm_hertz) / 2 / setup->pwm_hertz;
    uint64_t dead = ((uint64_t)setup->dead_time_ns * PER_US + 999) / 1000;
    int32_t dead_code = dead < 1024 ? dead_time((uint32_t)dead) : -1;
    if (steps > 65535 || dead_code < 0)
        return HAL_ERANGE;
    if (!plan(&w) || w.cycles >= steps)
        return HAL_ERANGE;

    adc_on();
    stop_converters();
    uint32_t tim = timer_fresh(motor.timer);
    if (w.gain)
        amplifiers_on(&w);
    m.watching = 0;
    if (w.over && !watch(&w, setup->over_volts, &m.watching))
        return HAL_ERANGE;
    m.last = w.last;
    m.converts = w.cycles + ADC_LATENCY_CYCLES;
    m.called = m.late = false;
    m.step = step;
    m.context = context;
    m.tim = tim;
    m.steps = steps;
    m.period = 2 * steps;
    m.count = (uint8_t)w.count;
    m.currents = setup->currents;
    m.trip = setup->trip;
    m.trip_high = setup->trip_high;
    m.trips = trip < 0 ? 0 : trips[trip].flag;

    /* RM 17.3.9: output n is high while the counter is below CCRn, and its complement otherwise. New
     * values count from an update, which a repetition counter of 1, set before the start, leaves only
     * at the bottom (RM 17.3.3). Without MOE all six are low. */
    io_put(TIM_CR1(tim), TIM_CENTRED | TIM_ARPE | TIM_URS);
    io_put(TIM_ARR(tim), steps);
    io_put(TIM_RCR(tim), 1);
    io_put(TIM_CCMR(tim, 1), 0x6868);
    io_put(TIM_CCMR(tim, 3), 0x7868); /* channel 4 the other way round */
    /* Its reference rises one step before the top and starts the converters, whatever MOE says: RM 17.4.2,
     * MMS. For TIM8 there is no such way: RM table 70 has only its channels, not its TRGO. */
    io_put(TIM_CCR(tim, 4), steps - 1);
    io_put(TIM_CR2(tim), 7u << 4);
    io_put(TIM_CCER(tim), 0x555);
    uint32_t protect = TIM_OSSI | TIM_OSSR | (uint32_t)dead_code;
    if (m.trips) {
        protect |= trips[trip].enable | (setup->trip_high ? trips[trip].high : 0);
        pin_signal(trips[trip].at, PUSH_PULL, NO_PULL);
    }
    if (w.over) {
        protect = also_breaks(tim, m.watching, protect);
        m.trips |= TIM_BIF;
    }
    io_put(TIM_BDTR(tim), protect);
    for (int i = 0; i < 6; i++)
        pin_signal(motor.out[i], PUSH_PULL, NO_PULL);

    arrange(&w);
    irq_enable(IRQ_ADC, FIRST_MOTOR);
    io_put(TIM_EGR(tim), TIM_UG);
    uint32_t old = io_irq_off();
    io_put(TIM_CR1(tim), TIM_CENTRED | TIM_ARPE | TIM_URS | TIM_CEN);
    /* Rather some cycles too early: samples that come just after a look at the clock are seen in the same handler,
     * while those that seem to come before their time would be counted for the period before. */
    uint32_t begun = ticks();
    m.served = begun - io_get(TIM_CNT(tim)) + steps - m.period;
    io_irq_restore(old);
    hal_motor_clear(motor); /* the input may have tripped while its pin was set up */
    return HAL_OK;
}

/* Left justified numbers would lose the lowest bits of full scale: 4095 has to become 65535. */
static uint16_t scaled(uint32_t value) {
    return (uint16_t)(value << 4 | value >> 8);
}

void ADC_IRQHandler(void);
IN_RAM void ADC_IRQHandler(void) {
    hal_motor_sample now = {0};
    uint16_t value[INPUTS];
    /* Samples that came just after this handler had begun were taken by it, but asked for it once more. */
    if (!(io_get(ADC_SR(m.last)) & JEOC))
        return;
    uint32_t since;
    do { /* again if the next ones arrived meanwhile */
        io_put(ADC_SR(m.last), ~JEOC);
        since = ticks() - m.served;
        for (uint32_t i = 0; i < m.count; i++)
            value[i] = scaled(io_get(m.from[i]));
    } while (io_get(ADC_SR(m.last)) & JEOC);
    for (uint32_t i = 0; i < m.count; i++)
        *(i < m.currents ? &now.current[i] : &now.input[i - m.currents]) = value[i];
    /* A period whose samples are still being converted does not count. */
    uint32_t periods = (since - m.converts) / m.period;
    m.served += periods * m.period;
    now.missed = (uint16_t)(periods - 1);
    now.late = m.late;
    m.late = false;
    m.called = true;
    m.step(m.context, &now);
    m.called = false;
    io_barrier();
}

IN_RAM void hal_motor_duty(hal_motor motor, uint16_t u, uint16_t v, uint16_t w) {
    (void)motor;
    const uint16_t duty[3] = {u, v, w};
    uint32_t steps[3];
    for (int i = 0; i < 3; i++)
        steps[i] = (duty[i] * m.steps + 32767) / 65535;
    /* The three have to be written between the same two updates: not shortly before one. */
    enum { WRITING = 100 };
    uint32_t old = io_irq_off();
    while ((io_get(TIM_CR1(m.tim)) & TIM_DIR) && io_get(TIM_CNT(m.tim)) < WRITING) {
    }
    for (uint32_t i = 0; i < 3; i++)
        io_put(TIM_CCR(m.tim, i + 1), steps[i]);
    /* The update is half a period behind the samples. */
    if (m.called && ticks() - m.served >= m.steps)
        m.late = true;
    io_irq_restore(old);
}

IN_RAM bool hal_motor_tripped(hal_motor motor) {
    (void)motor;
    return io_get(TIM_SR(m.tim)) & m.trips;
}

IN_RAM void hal_motor_on(hal_motor motor, bool on) {
    uint32_t old = io_irq_off(); /* the callback may call this, too */
    if (!on)
        io_clear(TIM_BDTR(m.tim), TIM_MOE);
    else if (!hal_motor_tripped(motor))
        io_set(TIM_BDTR(m.tim), TIM_MOE);
    /* It may have tripped in between, and be over. */
    if (hal_motor_tripped(motor))
        io_clear(TIM_BDTR(m.tim), TIM_MOE);
    io_irq_restore(old);
}

void hal_motor_clear(hal_motor motor) {
    (void)motor;
    bool trips_now = m.trip != HAL_NO_PIN && hal_pin_read(m.trip) == m.trip_high;
    if (m.trips && !trips_now && !over_now(m.watching))
        io_put(TIM_SR(m.tim), ~m.trips);
}
