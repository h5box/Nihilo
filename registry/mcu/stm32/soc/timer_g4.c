/* timer_g4.c - what the timers of an STM32G4 have of their own, see the list in timer.c: which triggers which, and
 * inputs that come from comparators and slow clocks (TIMx_TISEL). Citations are of the same manual. */

/* Tables 267, 291 and 307: the timers that are triggers of others, by number of the input */
static int trigger_input(int slave, int n) {
    (void)slave;
    switch (traits[n].block) {
    case B_TIM1:
        return 0;
    case B_TIM2:
        return 1;
    case B_TIM3:
        return 2;
    case B_TIM4:
        return 3;
#ifdef CHIP_IS_BIG
    case B_TIM5:
        return 4;
    case B_TIM20:
        return 9;
#endif
    case B_TIM8:
        return 5;
    case B_TIM15:
        return 6;
    case B_TIM16:
        return 7;
    case B_TIM17:
        return 8;
    }
    return -1;
}

static uint32_t cr2_own(nh_part *p, const timer_traits *has, uint32_t value) {
    (void)has;
    if (value & BIT(25))
        refuse(p, "the clock of an encoder as trigger output (MMS in TIMx_CR2)");
    return value & BIT(25);
}

static void modes_checks(nh_part *p, uint32_t mode) {
    if (mode >= 8 && mode < 12)
        refuse(p, "retriggerable one-pulse mode and pulses on compare (OCxM from 8 to 11)");
}

/* The clock security system is a source of a break that BKE alone lets through, figure 343. */
static void timers_lose_clock(nh_part *p, chip *c) {
    for (int n = 0; n < TIMERS; n++)
        if (traits[n].breaks && (c->tim[n].bdtr & BKE)) {
            timer_sync(p, c, n);
            stop_outputs(p, c, n, SBIF);
        }
}

static void timers_see_supply(nh_part *p, chip *c) {
    for (int n = 0; n < TIMERS; n++)
        if (traits[n].breaks && c->tim[n].by_system != ((c->tim[n].bdtr & BKE) && system_break(c))) {
            timer_sync(p, c, n);
            timer_breaks(p, c, n);
            timer_plan(p, c, n);
        }
}

/* What TIMx_TISEL can choose besides the pin, tables 263 to 266, 287 to 290, 305 and 306. The comparators are 1
 * to 7. */
enum { FROM_PIN, FROM_COMP1 = 1, FROM_COMP7 = 7, FROM_LSI, FROM_LSE, FROM_HSE, FROM_MCO, FROM_RTC, FROM_NOTHING };
static uint32_t input_source(const chip *c, int n, int input) {
    static const uint8_t sources[BLOCKS][4][11] = {
        [B_TIM1] = {{0, 1, 2, 3, 4}},
        [B_TIM8] = {{0, 1, 2, 3, 4}},
        [B_TIM2] = {{0, 1, 2, 3, 4, 5, 6, 7}, {0, 1, 2, 3, 4, 6}, {0, 4}, {0, 1, 2}},
        [B_TIM3] = {{0, 1, 2, 3, 4, 5, 6, 7}, {0, 1, 2, 3, 4, 5, 6, 7}, {0, 3}},
        [B_TIM4] = {{0, 1, 2, 3, 4, 5, 6, 7}, {0, 1, 2, 3, 4, 5, 6, 7}, {0, 5}, {0, 6}},
        [B_TIM15] = {{0, FROM_LSE, 1, 2, 5, 7}, {0, 2, 3, 6, 7}},
        [B_TIM16] = {{0, 6, FROM_MCO, FROM_HSE, FROM_RTC, FROM_LSE, FROM_LSI}},
        [B_TIM17] = {{0, 5, FROM_MCO, FROM_HSE, FROM_RTC, FROM_LSE, FROM_LSI}},
#ifdef CHIP_IS_BIG
        [B_TIM5] = {{0, FROM_LSI, FROM_LSE, FROM_RTC, 1, 2, 3, 4, 5, 6, 7}, {0, 1, 2, 3, 4, 5, 6, 7}},
        [B_TIM20] = {{0, 1, 2, 3, 4}},
#endif
    };
    uint32_t select = c->tim[n].tisel >> 8 * input & 15;
    uint32_t source = select <= 10 ? sources[traits[n].block][input][select] : 0;
    return source > COMPARATORS && source <= FROM_COMP7 ? FROM_NOTHING : select && !source ? FROM_NOTHING : source;
}

static bool input_line(const chip *c, int n, int input) {
    uint32_t source = input_source(c, n, input);
    if (source == FROM_PIN)
        return pad_seen(c, traits[n].block, SIG_CH1 + input);
    if (source <= FROM_COMP7)
        return c->comp[source - 1].told;
    return source <= FROM_HSE && c->slow[source - FROM_LSI].high;
}

static void timers_hear(nh_part *p, chip *c, uint32_t source) {
    for (int n = 0; n < TIMERS; n++)
        for (int i = 0; c->tim[n].tisel && i < traits[n].channels; i++)
            if (input_source(c, n, i) == source)
                timer_input(p, c, n, i, input_line(c, n, i));
}

static void timers_hear_comp(nh_part *p, chip *c, int comp) {
    for (int n = 0; n < TIMERS; n++)
        if ((c->tim[n].af1 | c->tim[n].af2) & BIT(1 + comp))
            breaks_change(p, c, n);
    timers_hear(p, c, FROM_COMP1 + (uint32_t)comp);
}

static nh_time slow_half(const chip *c, int k, uint32_t *rest) {
    uint64_t period = k == 2 ? c->rcc.period[O_HSE] * 32 : c->rcc.period[k ? O_LSE : O_LSI];
    uint64_t half = period / 2 + *rest;
    *rest = (uint32_t)(half % 1000);
    return (nh_time)(half / 1000);
}

/* An edge of LSI, LSE or HSE / 32 */
static void slow_due(nh_part *p, chip *c, int k) {
    c->slow[k].high = !c->slow[k].high;
    wait_time(c, WAIT_SLOW_LSI + k, c->now + slow_half(c, k, &c->slow[k].rest));
    timers_hear(p, c, FROM_LSI + (uint32_t)k);
}

/* These clocks have edges here only while a timer looks at them. */
static void slow_plan(chip *c) {
    static const uint8_t from[] = {O_LSI, O_LSE, O_HSE};
    for (int k = 0; k < 3; k++) {
        bool wanted = false;
        for (int n = 0; n < TIMERS; n++)
            if (c->tim[n].tisel && c->tim[n].clocked && (k < 2 || c->tim[n].or1 & BIT(0)))
                wanted |= input_source(c, n, 0) == FROM_LSI + (uint32_t)k;
        wanted = wanted && oscillator_ready(c, from[k]);
        if (!wanted)
            wait_time(c, WAIT_SLOW_LSI + k, NEVER);
        else if (c->due[WAIT_SLOW_LSI + k] == NEVER)
            wait_time(c, WAIT_SLOW_LSI + k, c->now + slow_half(c, k, &c->slow[k].rest));
    }
}

static void write_tisel(nh_part *p, chip *c, int n, uint32_t value) {
    timer *t = &c->tim[n];
    t->tisel = value & 0x0f0f0f0f >> 8 * (4 - traits[n].channels);
    for (int i = 0; i < traits[n].channels; i++) {
        uint32_t source = input_source(c, n, i);
        if (source == FROM_NOTHING)
            nh_fault(p, "TI%dSEL in %s_TISEL chooses an input that is reserved", i + 1, traits[n].name);
        else if (source > FROM_HSE)
            refuse(p, "MCO or the calendar as input of a timer (TIMx_TISEL)");
    }
    slow_plan(c);
    for (int i = 0; i < traits[n].channels; i++)
        timer_input(p, c, n, i, input_line(c, n, i));
}

static bool comp_told(const chip *c, int i) {
    return c->comp[i].told;
}

/* 31.8.19, of TIM16 and TIM17 */
static bool timer_has_more(const timer_traits *has, uint32_t reg) {
    return reg == TIM_OR1 && has->channels == 1;
}

static void timer_writes_more(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value) {
    (void)p;
    (void)reg;
    c->tim[n].or1 = value & BIT(0);
    slow_plan(c);
}
