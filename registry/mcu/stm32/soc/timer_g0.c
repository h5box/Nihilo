/* timer_g0.c - what the timers of the STM32G031 have of their own, see the list in timer.c. They have neither
 * comparators nor converters to analog to talk to. */

/* RM0444 tables 87, 91 and 92: the number of the input of a slave that brings another timer, or -1 */
static int trigger_input(int slave, int n) {
    int from = traits[n].block;
    switch (traits[slave].block) {
    case B_TIM1:
        return from == B_TIM2 ? 1 : from == B_TIM3 ? 2 : from == B_TIM17 ? 3 : -1;
    case B_TIM2:
        return from == B_TIM1 ? 0 : from == B_TIM3 ? 2 : from == B_TIM14 ? 3 : -1;
    case B_TIM3:
        return from == B_TIM1 ? 0 : from == B_TIM2 ? 1 : from == B_TIM14 ? 3 : -1;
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

static bool input_line(const chip *c, int n, int input) {
    return pad_seen(c, traits[n].block, SIG_CH1 + input);
}

static void slow_plan(chip *c) {
    (void)c;
}

static void write_tisel(nh_part *p, chip *c, int n, uint32_t value) {

    (void)c;
    (void)n;
    if (value)
        refuse(p, "another input of a timer than its pin (TIMx_TISEL)");
}

static bool comp_told(const chip *c, int i) {
    (void)c;
    (void)i;
    return false;
}

static uint32_t comp_blanks(const chip *c, int n) {
    (void)c;
    (void)n;
    return 0;
}

static void comp_tells(nh_part *p, chip *c) {
    (void)p;
    (void)c;
}

static void dac_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges) {
    (void)p;
    (void)c;
    (void)timer;
    (void)what;
    (void)edges;
}

static uint32_t dac_listens(const chip *c, int timer) {
    (void)c;
    (void)timer;
    return 0;
}

static bool timer_has_more(const timer_traits *has, uint32_t reg) {
    return reg == TIM_OR1 && has->slave;
}

static void timer_writes_more(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value) {
    (void)c;
    (void)n;
    (void)reg;
    if (value)
        refuse(p, "a comparator that clears OCxREF (TIMx_OR1)");
}
