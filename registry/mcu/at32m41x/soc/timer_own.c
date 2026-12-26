/* timer_own.c - what the timers of an AT32M41x have of their own, for registry/mcu/stm32/soc/timer.c, whose TIM1 they
 * are like: which starts which (RM tables 14-3, 14-7 and 14-12), and registers that ST does not have (RM 14.2.4,
 * 14.3.4, 14.3.5 and 14.4.4). */

static int trigger_input(int slave, int n) {
    int from = traits[n].block;
    switch (traits[slave].block) {
    case B_TMR1:
        return from == B_TMR9 ? 0 : from == B_TMR3 ? 2 : from == B_TMR4 ? 3 : -1;
    case B_TMR3:
        return from == B_TMR1 ? 0 : from == B_TMR9 ? 2 : from == B_TMR4 ? 3 : -1;
    case B_TMR4:
        return from == B_TMR1 ? 0 : from == B_TMR3 ? 2 : from == B_TMR9 ? 3 : -1;
    case B_TMR9:
        return from == B_TMR3 ? 1 : from == B_TMR10 ? 2 : from == B_TMR11 ? 3 : -1;
    }
    return -1;
}

/* CHxSEL (RM 14.2.4.22, 14.2.4.23, 14.3.4.19, 14.3.5.17 and 14.4.4.27): the number of the comparator that is an input
 * instead of the pin, -1 for the pin and -2 for what is not modelled or reserved */
static int input_from(int n, int input, uint32_t code) {
    int block = traits[n].block;
    if (!code)
        return -1;
    if (input < 2 && code <= 2)
        return (int)code - 1;
    if ((block == B_TMR3 || block == B_TMR4) && input >= 2 && code == 1)
        return (block == B_TMR3) == (input == 2) ? 0 : 1;
    return -2;
}

static int input_of(const chip *c, int n, int input) {
    return input_from(n, input, c->tim[n].tisel >> 8 * input & 15);
}

static bool input_line(const chip *c, int n, int input) {
    int from = input_of(c, n, input);
    return from >= 0 ? c->comp[from].told : pad_seen(c, traits[n].block, SIG_CH1 + input);
}

static void timers_hear_comp(nh_part *p, chip *c, int comp) {
    for (int n = 0; n < TIMERS; n++) {
        if ((c->tim[n].af1 | c->tim[n].af2) & BIT(1 + comp))
            breaks_change(p, c, n);
        for (int i = 0; c->tim[n].tisel && i < traits[n].channels; i++)
            if (input_of(c, n, i) == comp)
                timer_input(p, c, n, i, input_line(c, n, i));
    }
}

static void slow_plan(chip *c) {
    (void)c;
}

static void write_tisel(nh_part *p, chip *c, int n, uint32_t value) {
    for (int i = 0; i < traits[n].channels; i++)
        if (input_from(n, i, value >> 8 * i & 15) == -2) {
            refuse(p, "another input of a timer than its pin or a comparator (TMRx_CHSEL)");
            value &= ~(15u << 8 * i);
        }
    c->tim[n].tisel = value & 0x0f0f0f0f;
    for (int i = 0; i < traits[n].channels; i++)
        timer_input(p, c, n, i, input_line(c, n, i));
}

static bool comp_told(const chip *c, int i) {
    return c->comp[i].told;
}

/* RM 4.1.4: the clock fail detector is a brake of TMR1, TMR9, TMR10 and TMR11. Only TMR1 has a flag of its own for it
 * (SBRKIF); that BRKEN lets it through is what ST says of the same bit. */
static void timers_lose_clock(nh_part *p, chip *c) {
    for (int n = 0; n < TIMERS; n++)
        if (traits[n].breaks && c->tim[n].clocked && (c->tim[n].bdtr & BKE)) {
            timer_sync(p, c, n);
            stop_outputs(p, c, n, traits[n].breaks > 1 ? SBIF : BIF);
        }
}

/* RM 14.4.4.7: in the modes 12 and 13 the manual combines two channels by an exclusive or, where ST has an or and an
 * and, and it draws neither. */
static void modes_checks(nh_part *p, uint32_t mode) {
    if (mode >= 8 && mode < 14)
        refuse(p, "retriggerable one-pulse mode and combined PWM (CxOCTRL from 8 to 13 in TMRx_CMx)");
}

static uint32_t cr2_own(nh_part *p, const timer_traits *has, uint32_t value) {
    if (value & BIT(30))
        refuse(p, "a compare value of its own for counting down (IASYMEN in TMR1_CTRL2)");
    return has->breaks > 1 ? value & TRGOUT2EN : 0;
}

enum { TMR_BLKCTRL = 0x70, TMR_C1ADT = 0x80, TMR_C4ADT = 0x8c };

static bool timer_has_more(const timer_traits *has, uint32_t reg) {
    if (reg == TIM_OR1)
        return has->channels > 2;
    if (reg == TMR_BLKCTRL)
        return has->channels > 2 && !has->breaks;
    return reg >= TMR_C1ADT && reg <= TMR_C4ADT && has->breaks > 1;
}

static void timer_writes_more(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value) {
    (void)c;
    (void)n;
    if (!value)
        return;
    if (reg == TIM_OR1)
        refuse(p, "a comparator that clears CxORAW (TMRx_OPT1)");
    else if (reg == TMR_BLKCTRL)
        refuse(p, "blanking of a comparator (TMRx_BLKCTRL)");
    /* TMR1_CxADT says nothing without IASYMEN. */
}
