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
        refuse(p, "another input of a timer than its pin (TMRx_CHSEL)");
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
