/* hal_motor.c - hal_motor.h for the STM32G4: a timer whose middle of the period triggers ADC1 and ADC2,
 * which interrupt when all inputs are converted. RM is RM0440 Rev 8. */
#include "hal_motor.h"
#include "stm32.h"

enum { INPUTS = 7, RANKS = 4 };

static struct {
    void (*step)(void *context, const hal_motor_sample *now);
    void *context;
    uint32_t tim, period; /* cycles */
    uint32_t steps;       /* of the timer in half a period */
    uint32_t last;        /* waits for its end: the converter that is ready later */
    uint32_t served;      /* ticks() at which the last sample that counted could be taken */
    uint32_t converts;    /* cycles from there until they are converted */
    uint32_t since;       /* cycles from that moment to `begun`, when the callback was called */
    uint32_t begun;
    bool called, late; /* it is under way; and has said its duties too late */
    uint32_t trips;    /* flags of the break input in use */
    hal_pin trip;
    bool trip_high;
    uint32_t watching; /* the comparators in use, a bit each */
    uint8_t count, currents;
    uint32_t from[INPUTS]; /* registers in which currents and inputs arrive */
} m;

/* Break inputs and their alternate functions; `second` are those of BKIN2. */
static const struct {
    hal_pin pin;
    uint8_t timer, second, function;
} trips[] = {
    {HAL_PA6, HAL_TIM1, 0, HAL_AF_TIM1_BKIN_PA6},    {HAL_PA15, HAL_TIM1, 0, HAL_AF_TIM1_BKIN_PA15},
    {HAL_PB8, HAL_TIM1, 0, HAL_AF_TIM1_BKIN_PB8},    {HAL_PB10, HAL_TIM1, 0, HAL_AF_TIM1_BKIN_PB10},
    {HAL_PB12, HAL_TIM1, 0, HAL_AF_TIM1_BKIN_PB12},  {HAL_PC13, HAL_TIM1, 0, HAL_AF_TIM1_BKIN_PC13},
    {HAL_PA11, HAL_TIM1, 1, HAL_AF_TIM1_BKIN2_PA11}, {HAL_PC3, HAL_TIM1, 1, HAL_AF_TIM1_BKIN2_PC3},
    {HAL_PA0, HAL_TIM8, 0, HAL_AF_TIM8_BKIN_PA0},    {HAL_PA6, HAL_TIM8, 0, HAL_AF_TIM8_BKIN_PA6},
    {HAL_PA10, HAL_TIM8, 0, HAL_AF_TIM8_BKIN_PA10},  {HAL_PB7, HAL_TIM8, 0, HAL_AF_TIM8_BKIN_PB7},
    {HAL_PD2, HAL_TIM8, 0, HAL_AF_TIM8_BKIN_PD2},    {HAL_PB6, HAL_TIM8, 1, HAL_AF_TIM8_BKIN2_PB6},
    {HAL_PC9, HAL_TIM8, 1, HAL_AF_TIM8_BKIN2_PC9},
};

/* RM table 204: the pins that each of the first three amplifiers can hear, by VP_SEL, and where their outputs
 * meet a converter. */
enum { AMPLIFIERS = 3, AMP_INPUTS = 3 };
static const struct {
    hal_pin pin[AMP_INPUTS];
    uint8_t second, channel;
} amplifiers[AMPLIFIERS] = {
    {{HAL_PA1, HAL_PA3, HAL_PA7}, 0, 13},
    {{HAL_PA7, HAL_PB14, HAL_PB0}, 1, 16},
    {{HAL_PB0, HAL_PB13, HAL_PA1}, 1, 18},
};
#define OPAMP_CSR(i) (0x40010300u + 4 * (i))
#define OPAEN BIT(0)
#define OPAMP_SET (2u << 5 | BIT(7) | BIT(8)) /* its own gain, high speed, output to the converter */

/* VP_SEL of the input at which an amplifier hears a pin; AMP_INPUTS: at none */
static uint32_t amp_input(uint32_t amplifier, hal_pin pin) {
    uint32_t i = 0;
    while (i < AMP_INPUTS && amplifiers[amplifier].pin[i] != pin)
        i++;
    return i;
}

/* RM table 199: the two pins that each comparator can hear, by INPSEL. Of those that neither ADC1 nor
 * ADC2 reaches only PB13 is here, which hal_adc_read() knows. Table 200, INMSEL 4: the channel of DAC3 or DAC4 that
 * each compares with. */
static const struct {
    hal_pin pin[2];
    uint8_t dac, channel;
} comparators[] = {
    {{HAL_PA1, HAL_PB1}, 0, 0},     {{HAL_PA7, HAL_PA3}, 0, 1},     {{HAL_PA0, HAL_PC1}, 0, 0},
    {{HAL_PB0, HAL_NO_PIN}, 0, 1},
#ifdef STM32G474
    {{HAL_PB13, HAL_NO_PIN}, 1, 0}, {{HAL_PB11, HAL_NO_PIN}, 1, 1}, {{HAL_PB14, HAL_NO_PIN}, 1, 0},
#endif
};
#define COMP_CSR(i) (0x40010200u + 4 * (i))
#define COMP_EN BIT(0)
#define COMP_VALUE BIT(30)
#define DAC34(dac) (0x50001000u + 0x400 * (dac))
#define DAC_CR(dac) (DAC34(dac) + 0x00)
#define DAC_DHR12R(dac, k) (DAC34(dac) + 0x08 + 0x0c * (k))
#define DAC_MCR(dac) (DAC34(dac) + 0x3c)

/* The comparator that hears a pin; how many there are: none does */
static uint32_t comparator_of(hal_pin pin) {
    uint32_t i = 0;
    while (i < COUNT(comparators) && comparators[i].pin[0] != pin && comparators[i].pin[1] != pin)
        i++;
    return i;
}

/* Whether each of the currents that are to be watched has a comparator of its own */
static bool watchable(const hal_motor_setup *setup) {
    if (setup->over && (setup->over >> setup->currents || !(setup->over_volts > 0)))
        return false;
    for (uint32_t i = 0, used = BIT(COUNT(comparators)); setup->over >> i; i++) {
        uint32_t own = BIT(comparator_of(setup->current[i].pin));
        if (setup->over >> i & 1 && used & own)
            return false;
        used |= setup->over >> i & 1 ? own : 0;
    }
    return true;
}

/* Sets comparators to `over_volts` above what their pins have now, and says in `watching` which. Where two compare
 * with the same converter to analog, both have the higher of their thresholds. */
static bool watch(const hal_motor_setup *setup, uint32_t *watching) {
    uint32_t code[2][2] = {{0, 0}, {0, 0}}, supply = hal_supply_mv();
    if (!supply)
        return false;
    clocks_on(RCC_APB2ENR, BIT(0)); /* RM 25.3.2: SYSCFG has the clock of the comparators, too */
    for (uint32_t i = 0; setup->over >> i; i++) {
        if (!(setup->over >> i & 1))
            continue;
        hal_adc in = setup->current[i];
        uint32_t sum = 0, comparator = comparator_of(in.pin);
        for (int k = 0; k < 16; k++)
            sum += hal_adc_read(in);
        float steps = 4096 * ((float)sum / (16 * 65535.0f) + 1000 * setup->over_volts / (float)supply);
        if (!(steps < 4095))
            return false;
        uint32_t *own = &code[comparators[comparator].dac][comparators[comparator].channel];
        *own = (uint32_t)steps >= *own ? (uint32_t)steps + 1 : *own;
        io_put(COMP_CSR(comparator), COMP_EN | 4u << 4 | (comparators[comparator].pin[1] == in.pin ? BIT(8) : 0));
        *watching |= BIT(comparator);
    }
    for (uint32_t dac = 0; dac < 2; dac++) {
        if (!(code[dac][0] | code[dac][1]))
            continue;
        clocks_on(RCC_AHB2ENR, BIT(18 + dac));
        io_put(DAC_CR(dac), 0);
        io_put(DAC_MCR(dac), 2u << 14 | 3u << 16 | 3u); /* RM table 191: beyond 160 MHz; both to the inside */
        io_put(DAC_DHR12R(dac, 0), code[dac][0]);
        io_put(DAC_DHR12R(dac, 1), code[dac][1]);
        io_put(DAC_CR(dac), BIT(16) | BIT(0));
    }
    hal_delay_us(10); /* DS table 73: 5 us until a comparator has started; table 70: a converter takes 1.4 */
    return true;
}

/* What is measured, and how */
typedef struct wiring {
    hal_pin pins[INPUTS];
    uint32_t count, currents, gain;
    uint8_t amp[3]; /* the amplifier of each current, if there is a gain */
    uint32_t last;  /* the converter that is ready later */
} wiring;

/* Gives each current an amplifier of its own, so that both converters have one. */
static bool amplify(wiring *w) {
    for (uint32_t a = 0; a < AMPLIFIERS; a++)
        for (uint32_t b = 0; b < AMPLIFIERS; b++) {
            const uint32_t amps[3] = {a, b, AMPLIFIERS - a - b}; /* the third is the one that is left */
            bool fits = a != b && (w->currents == 3 || !a || !b);
            for (uint32_t i = 0; fits && i < w->currents; i++)
                fits = amp_input(amps[i], w->pins[i]) < AMP_INPUTS;
            for (uint32_t i = 0; fits && i < w->currents; i++)
                w->amp[i] = (uint8_t)amps[i];
            if (fits)
                return true;
        }
    return false;
}

/* The channel that brings input i to a converter; 0 for none */
static uint32_t channel_of(uint32_t adc, const wiring *w, uint32_t i) {
    if (!w->gain || i >= w->currents)
        return adc_channel(adc, w->pins[i]);
    return amplifiers[w->amp[i]].second == (adc == ADC2) ? amplifiers[w->amp[i]].channel : 0;
}

/* RM 25.3.5: the feedback inside gives 2 << code. DS table 74: an amplifier wakes up within 6 us. */
static void amplifiers_on(const wiring *w) {
    uint32_t code = 0;
    while (2u << code < w->gain)
        code++;
    clocks_on(RCC_APB2ENR, BIT(0)); /* RM 25.3.2: the clock of SYSCFG */
    for (uint32_t i = 0; i < w->currents; i++) {
        uint32_t set = OPAMP_SET | code << 14 | amp_input(w->amp[i], w->pins[i]) << 2;
        io_put(OPAMP_CSR(w->amp[i]), 0); /* RM 25.3.5: it is set up while it is off */
        io_put(OPAMP_CSR(w->amp[i]), set);
        io_put(OPAMP_CSR(w->amp[i]), set | OPAEN);
    }
    hal_delay_us(7);
}

/* Code of a dead time of at least so many cycles, RM 28.6.20; -1 if there is none. */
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

/* Who converts what: bit i of a plan gives input i to ADC2. Of the currents, as many as there are
 * converters come at a time. Among the plans that these pins allow, the one that is ready first. */
static bool feasible(uint32_t plan, wiring *w, uint32_t *cycles) {
    uint32_t ranks[2] = {0, 0}, time[2] = {0, 0};
    for (uint32_t i = 0; i < w->count; i++) {
        uint32_t k = plan >> i & 1;
        if (!channel_of(k ? ADC2 : ADC1, w, i) || ++ranks[k] > (i < w->currents ? (w->currents + 1) / 2 : RANKS))
            return false;
        time[k] += i < w->currents ? ADC_CURRENT_CYCLES : ADC_INPUT_CYCLES;
    }
    w->last = time[1] > time[0] ? ADC2 : ADC1;
    *cycles = time[time[1] > time[0]];
    return true;
}

static void arrange(uint32_t plan, const wiring *w, uint32_t trigger) {
    for (uint32_t k = 0; k < 2; k++) {
        uint32_t adc = k ? ADC2 : ADC1, ranks = 0, sequence = 0;
        for (uint32_t i = 0; i < w->count; i++) {
            if ((plan >> i & 1) != k)
                continue;
            uint32_t channel = channel_of(adc, w, i);
            adc_sampling(adc, channel, i < w->currents ? SAMPLE_12_5 : SAMPLE_24_5);
            sequence |= channel << (9 + 6 * ranks++);
            m.from[i] = ADC_JDR(adc, ranks);
            hal_pin_mode(w->pins[i], HAL_ANALOG);
        }
        io_put(ADC_IER(adc), adc == w->last ? JEOS : 0);
        io_put(ADC_ISR(adc), JEOS);
        if (ranks) {
            io_put(ADC_JSQR(adc), sequence | BIT(7) | trigger << 2 | (ranks - 1)); /* at the rising edge */
            io_set(ADC_CR(adc), JADSTART);
        }
    }
}

static void stop_converters(void) {
    for (uint32_t k = 0; k < 2; k++) {
        uint32_t adc = k ? ADC2 : ADC1;
        if (io_get(ADC_CR(adc)) & JADSTART) {
            io_set(ADC_CR(adc), JADSTP);
            if (!turns(ADC_CR(adc), JADSTART, 0, 1000))
                io_give_up();
        }
    }
}

int hal_motor_init(hal_motor motor, const hal_motor_setup *setup,
                   void (*step)(void *context, const hal_motor_sample *now), void *context) {
    wiring w = {.currents = setup->currents, .gain = setup->gain > 1 ? setup->gain : 0};
    uint32_t plan = 0, best = UINT32_MAX;
    if (motor.timer != HAL_TIM1 && motor.timer != HAL_TIM8)
        return HAL_ERANGE;
    if (setup->currents < 2 || setup->currents > 3 || setup->inputs > 4 || !setup->pwm_hertz ||
        (w.gain & (w.gain - 1)) || w.gain > 64 || !watchable(setup))
        return HAL_ERANGE;
    for (int i = 0; i < setup->currents; i++)
        w.pins[w.count++] = setup->current[i].pin;
    for (int i = 0; i < setup->inputs; i++)
        w.pins[w.count++] = setup->input[i].pin;

    if (w.gain && !amplify(&w))
        return HAL_ERANGE;

    int trip = -1;
    for (int i = 0; i < (int)(sizeof trips / sizeof trips[0]); i++)
        if (trips[i].pin == setup->trip && trips[i].timer == motor.timer)
            trip = i;
    if (trip < 0 && setup->trip != HAL_NO_PIN)
        return HAL_ERANGE;

    uint32_t steps = (HERTZ + setup->pwm_hertz) / 2 / setup->pwm_hertz;
    uint64_t dead = ((uint64_t)setup->dead_time_ns * PER_US + 999) / 1000;
    int32_t dead_code = dead < 1024 ? dead_time((uint32_t)dead) : -1;
    if (steps > 65535 || dead_code < 0)
        return HAL_ERANGE;
    for (uint32_t i = 0, cycles; i < 1u << w.count; i++)
        if (feasible(i, &w, &cycles) && cycles < best)
            best = cycles, plan = i;
    /* The second half: a conversion of hal_adc_read(), which one of ours would break off, fits between. */
    if (best >= steps || best + ADC_READ_CYCLES >= 2 * steps)
        return HAL_ERANGE;

    adc_on();
    stop_converters();
    uint32_t tim = timer_fresh(motor.timer);
    feasible(plan, &w, &best); /* says once more who is last */
    if (w.gain)
        amplifiers_on(&w);
    m.watching = 0;
    if (setup->over && !watch(setup, &m.watching))
        return HAL_ERANGE;
    m.last = w.last;
    m.converts = best + ADC_LATENCY_CYCLES;
    m.step = step;
    m.context = context;
    m.called = m.late = false;
    m.tim = tim;
    m.steps = steps;
    m.period = 2 * steps;
    m.count = (uint8_t)w.count;
    m.currents = setup->currents;
    m.trip = setup->trip;
    m.trip_high = setup->trip_high;
    m.trips = trip < 0 ? 0 : trips[trip].second ? TIM_B2IF : TIM_BIF;

    /* RM 28.3.14: output n is high while the counter is below CCRn, and its complement otherwise. New
     * values count from an update, which a repetition counter of 1, set before the start, leaves only
     * at the bottom (RM 28.3.3). Without MOE all six are low. */
    io_put(TIM_CR1(tim), TIM_CENTRED | TIM_ARPE | TIM_URS);
    io_put(TIM_ARR(tim), steps);
    io_put(TIM_RCR(tim), 1);
    io_put(TIM_CCMR(tim, 1), 0x6868);
    io_put(TIM_CCMR(tim, 3), 0x7868); /* channel 4 the other way round */
    /* Its reference rises one step before the top and starts the converters: RM 28.6.2, MMS. */
    io_put(TIM_CCR(tim, 4), steps - 1);
    io_put(TIM_CR2(tim), 7u << 4);
    io_put(TIM_CCER(tim), 0x555);
    uint32_t protect = TIM_OSSI | TIM_OSSR | (uint32_t)dead_code;
    if (m.trips == TIM_BIF) /* the input has to stay for 8 cycles, 47 ns */
        protect |= TIM_BKE | 3u << 16 | (setup->trip_high ? TIM_BKP : 0);
    else if (m.trips)
        protect |= TIM_BK2E | 3u << 20 | (setup->trip_high ? TIM_BK2P : 0);
    if (m.trips)
        pin_signal((hal_signal){setup->trip, trips[trip].function}, PUSH_PULL, NO_PULL);
    if (setup->over) {
        /* Of the pin and the comparators any one is enough; they are active high, so a pin that is not is turned
         * round. The filter of both waits for 24 cycles, 0.14 us: a transistor that switches makes a
         * spike in its shunt. */
        io_put(TIM_AF1(tim), m.watching << 1 | (protect & TIM_BKE ? BIT(0) | (setup->trip_high ? 0 : BIT(9)) : 0));
        protect = (protect & ~(15u << 16)) | TIM_BKE | TIM_BKP | 6u << 16;
        m.trips |= TIM_BIF;
    }
    io_put(TIM_BDTR(tim), protect);
    for (int i = 0; i < 6; i++)
        pin_signal(motor.out[i], PUSH_PULL, NO_PULL);

    arrange(plan, &w, motor.timer == HAL_TIM8 ? 9 : 0); /* RM table 167: its TRGO */
    irq_enable(IRQ_ADC1_2, FIRST_MOTOR);
    io_put(TIM_EGR(tim), TIM_UG);
    uint32_t old = io_irq_off();
    io_put(TIM_CR1(tim), TIM_CENTRED | TIM_ARPE | TIM_URS | TIM_CEN);
    m.served = ticks() + steps - m.period;
    io_irq_restore(old);
    hal_motor_clear(motor); /* the input may have tripped while its pin was set up */
    return HAL_OK;
}

/* Left justified numbers would lose the lowest bits of full scale: 4095 has to become 65535. */
static inline uint16_t scaled(uint32_t value) {
    return (uint16_t)(value << 4 | value >> 8);
}

void ADC1_2_IRQHandler(void);
IN_RAM void ADC1_2_IRQHandler(void) {
    hal_motor_sample now = {0};
    uint16_t value[INPUTS];
    /* Samples that came just after this handler had begun were taken by it, but asked for it once more. */
    if (!(io_get(ADC_ISR(m.last)) & JEOS))
        return;
    uint32_t since;
    do { /* again if the next ones arrived meanwhile */
        io_put(ADC_ISR(ADC1), JEOS);
        io_put(ADC_ISR(ADC2), JEOS);
        since = ticks() - m.served;
        for (uint32_t i = 0; i < m.count; i++)
            value[i] = scaled(io_get(m.from[i]));
    } while (io_get(ADC_ISR(m.last)) & JEOS);
    for (uint32_t i = 0; i < m.count; i++)
        *(i < m.currents ? &now.current[i] : &now.input[i - m.currents]) = value[i];
    /* A period whose samples are still being converted does not count. */
    uint32_t periods = (since - m.converts) / m.period;
    m.since = ticks() - m.served - periods * m.period;
    m.begun = cycles();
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
    if (m.called && m.since + (cycles() - m.begun) >= m.steps)
        m.late = true;
    io_irq_restore(old);
}

static inline bool tripped(void) {
    return io_get(TIM_SR(m.tim)) & m.trips;
}

IN_RAM bool hal_motor_tripped(hal_motor motor) {
    (void)motor;
    return tripped();
}

IN_RAM void hal_motor_on(hal_motor motor, bool on) {
    (void)motor;
    uint32_t old = io_irq_off(); /* the callback may call this, too */
    if (!on)
        io_clear(TIM_BDTR(m.tim), TIM_MOE);
    else if (!tripped())
        io_set(TIM_BDTR(m.tim), TIM_MOE);
    /* It may have tripped in between, and be over. */
    if (tripped())
        io_clear(TIM_BDTR(m.tim), TIM_MOE);
    io_irq_restore(old);
}

void hal_motor_clear(hal_motor motor) {
    (void)motor;
    bool trips = m.trip != HAL_NO_PIN && hal_pin_read(m.trip) == m.trip_high;
    for (uint32_t i = 0; m.watching >> i; i++)
        trips |= m.watching >> i & 1 && io_get(COMP_CSR(i)) & COMP_VALUE;
    if (m.trips && !trips)
        io_put(TIM_SR(m.tim), ~m.trips);
}
