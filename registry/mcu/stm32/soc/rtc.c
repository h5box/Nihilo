/* rtc.c - the real-time clock (RM chapter 37, RM0444 chapter 30): its calendar and its wake-up timer, which go on
 * during resets and in the Stop modes.
 *
 * Left out and refused: alarms, timestamps, the internal ones of VBAT too, corrections of the rate, summer time,
 * hours of 12, the reference of 50 Hz, the outputs, and the clock from HSE. */

enum {
    RTC_TR = 0x00,
    RTC_DR = 0x04,
    RTC_SSR = 0x08,
    RTC_ICSR = 0x0c,
    RTC_PRER = 0x10,
    RTC_WUTR = 0x14,
    RTC_CR = 0x18,
    RTC_WPR = 0x24,
    RTC_ALRMBSSR = 0x4c,
    RTC_SR = 0x50,
    RTC_MISR = 0x54,
    RTC_SCR = 0x5c,
};
/* RTC_ICSR */
#define ALARMS_OPEN 3u
#define WUTWF BIT(2)
#define INITS BIT(4)
#define RSF BIT(5)
#define INITF BIT(6)
#define RTC_INIT BIT(7)
/* RTC_CR */
#define WUCKSEL 7u
#define BYPSHAD BIT(5)
#define WUTE BIT(10)
#define WUTIE BIT(14)
#define RTC_BKP BIT(18)
/* Pad driver settings for TAMPALRM: inert while all outputs (OSEL, COE, TAMPOE, OUT2EN) are off. */
#define RTC_TAMPALRM_PU BIT(29)
#define RTC_TAMPALRM_TYPE BIT(30)
#define WUTF BIT(2) /* of RTC_SR, RTC_MISR and RTC_SCR */

#define DAY 86400u
#define CENTURY 36525u /* days, 2000 to 2099 */

/* ------------------------------------------------------------------- time */

/* Periods of its clock since `from`, and fs of one; 0 while there is none */
static uint64_t rtc_period(const chip *c) {
    uint32_t source = c->rcc.bdcr >> 8 & 3;
    if (!(c->rcc.bdcr & RTCEN) || (source != 1 && source != 2))
        return 0;
    int which = source == 1 ? O_LSE : O_LSI;
    return oscillator_ready(c, which) ? c->rcc.period[which] : 0;
}

static uint64_t rtc_count(const chip *c) {
    const rtc *r = &c->rtc;
    return r->count + (r->period && c->now > r->from ? (c->now - r->from) * 1000 / r->period : 0);
}

static nh_time rtc_moment(const chip *c, uint64_t count) {
    const rtc *r = &c->rtc;
    if (!r->period || count == NEVER)
        return NEVER;
    return count <= r->count ? c->now : r->from + ((count - r->count) * r->period + 999) / 1000;
}

/* Periods for a step of RTC_SSR, and for a second */
static uint64_t rtc_step(const rtc *r) {
    return (r->prer >> 16 & 127) + 1;
}
static uint64_t rtc_second(const rtc *r) {
    return rtc_step(r) * ((r->prer & 0x7fff) + 1);
}

static void rtc_tell(nh_part *p, chip *c) {
    bool on = c->rtc.wakes && c->rtc.cr & WUTIE;
    if (on == c->rtc.calls)
        return;
    c->rtc.calls = on;
    exti_rtc(p, c, on);
}

static void rtc_plan(chip *c) {
    wait_time(c, WAIT_RTC, rtc_moment(c, c->rtc.next));
}

/* The timer counts periods of a divider that never stops (RM 37.6.6), or the seconds of the calendar. */
static uint64_t rtc_unit(const rtc *r) {
    uint32_t code = r->cr & WUCKSEL;
    return code >= 4 ? rtc_second(r) : 16u >> code;
}
static uint64_t rtc_units(const rtc *r) {
    return (uint64_t)(r->wutr & 0xffff) + 1 + ((r->cr & WUCKSEL) >= 6 ? 0x10000 : 0);
}

static void rtc_due(nh_part *p, chip *c, int n) {
    (void)n;
    rtc *r = &c->rtc;
    r->wakes = true;
    r->next += rtc_units(r) * rtc_unit(r);
    rtc_plan(c);
    rtc_tell(p, c);
}

/* What takes the program by two periods waits for the clock if there is none. */
static nh_time rtc_soon(const chip *c) {
    return c->rtc.period ? c->now + 2 * c->rtc.period / 1000 : NEVER;
}

/* Its clock has come or gone, or has another rate. */
static void rtc_clock(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    rtc *r = &c->rtc;
    uint64_t period = rtc_period(c);
    if (period == r->period)
        return;
    if (r->period && c->now > r->from) {
        uint64_t gone = (c->now - r->from) * 1000 / r->period;
        r->count += gone;
        r->from += gone * r->period / 1000;
    }
    if (!r->period || c->now < r->from)
        r->from = c->now;
    r->period = period;
    nh_time *waits[] = {&r->stands, &r->opens, &r->fresh};
    for (int i = 0; i < 3; i++)
        if (*waits[i] == NEVER)
            *waits[i] = rtc_soon(c);
    rtc_plan(c);
}

/* The state after a reset of its domain, RM 37.6 */
static void rtc_clear(nh_part *p, chip *c) {
    c->rtc =
        (rtc){.prer = 0x007f00ff, .wutr = 0xffff, .next = NEVER, .fresh = NEVER, .weekday = 1, .calls = c->rtc.calls};
    rtc_plan(c);
    rtc_tell(p, c);
}

/* A reset of the chip leaves it running, but it has forgotten the key and the copy of the calendar. */
static void rtc_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    c->rtc.keys = 0;
    c->rtc.init = c->rtc.locked = false;
    c->rtc.shown = 0;
    c->rtc.fresh = rtc_soon(c);
    rtc_plan(c);
}

/* --------------------------------------------------------------- calendar */

static uint32_t bcd(uint32_t n) {
    return n / 10 << 4 | n % 10;
}
static uint32_t binary(uint32_t two) {
    return (two >> 4) * 10 + (two & 15);
}

/* Of the years from 2000 to 2099 every fourth is a leap year. */
static uint32_t month_days(uint32_t year, uint32_t month) {
    return month == 2 ? (year % 4 ? 28 : 29) : month == 4 || month == 6 || month == 9 || month == 11 ? 30 : 31;
}

/* Seconds since 2000 began */
static uint64_t calendar(uint32_t tr, uint32_t dr) {
    uint32_t year = binary(dr >> 16 & 0xff), month = binary(dr >> 8 & 0x1f), days = binary(dr & 0x3f) - 1;
    days += year * 365 + (year + 3) / 4;
    for (uint32_t m = 1; m < month; m++)
        days += month_days(year, m);
    return (uint64_t)days * DAY + binary(tr >> 16 & 0x3f) * 3600 + binary(tr >> 8 & 0x7f) * 60 + binary(tr & 0x7f);
}

static bool calendar_exists(uint32_t tr, uint32_t dr) {
    uint32_t month = binary(dr >> 8 & 0x1f), day = binary(dr & 0x3f);
    return month >= 1 && month <= 12 && day >= 1 && day <= month_days(binary(dr >> 16 & 0xff), month) &&
           (dr >> 13 & 7) && binary(tr >> 16 & 0x3f) < 24 && binary(tr >> 8 & 0x7f) < 60 && binary(tr & 0x7f) < 60;
}

static uint32_t date_word(const rtc *r, uint32_t days) {
    uint32_t weekday = (r->weekday - 1 + days) % 7 + 1, year = 0, month = 1;
    days %= CENTURY;
    for (uint32_t all; days >= (all = year % 4 ? 365 : 366); days -= all)
        year++;
    for (uint32_t all; days >= (all = month_days(year, month)); days -= all)
        month++;
    return bcd(year) << 16 | weekday << 13 | bcd(month) << 8 | bcd(days + 1);
}

static uint32_t calendar_word(const rtc *r, uint32_t reg, uint64_t count) {
    count = count > r->zero ? count - r->zero : 0;
    uint64_t seconds = r->start + count / rtc_second(r);
    uint32_t now = (uint32_t)(seconds % DAY);
    if (reg == RTC_SSR)
        return (r->prer & 0x7fff) - (uint32_t)(count % rtc_second(r) / rtc_step(r));
    if (reg == RTC_DR)
        return date_word(r, (uint32_t)(seconds / DAY));
    return bcd(now / 3600) << 16 | bcd(now / 60 % 60) << 8 | bcd(now % 60);
}

/* RM 37.3.9: without BYPSHAD a program sees a copy, which follows two periods after RSF was cleared and stands
 * still while the chip is stopped. Who has read the time sees the date that belongs to it. */
static uint32_t calendar_read(chip *c, uint32_t reg) {
    rtc *r = &c->rtc;
    if (r->init)
        return reg == RTC_TR ? r->tr : reg == RTC_DR ? r->dr : 0;
    if (r->cr & BYPSHAD)
        return calendar_word(r, reg, rtc_count(c));
    if (!r->locked && c->now >= r->fresh)
        r->shown = rtc_count(c);
    r->locked = reg != RTC_DR;
    return calendar_word(r, reg, r->shown);
}

/* The chip has stood still since `count`. */
static void rtc_woken(chip *c, uint64_t count) {
    if (c->now < c->rtc.fresh)
        return;
    c->rtc.shown = count;
    c->rtc.fresh = rtc_soon(c);
}

/* -------------------------------------------------------------- registers */

static uint32_t rtc_icsr(const chip *c) {
    const rtc *r = &c->rtc;
    bool copied = !r->init && !(r->cr & BYPSHAD) && c->now >= r->fresh;
    return ALARMS_OPEN | (!(r->cr & WUTE) && c->now >= r->opens ? WUTWF : 0) | (r->start >= 366 * DAY ? INITS : 0) |
           (copied ? RSF : 0) | (r->init ? RTC_INIT | (c->now >= r->stands ? INITF : 0) : 0);
}

static uint32_t rtc_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const rtc *r = &c->rtc;
    uint32_t value = 0, word = reg & ~3u;
    switch (word) {
    case RTC_TR:
    case RTC_DR:
    case RTC_SSR:
        value = calendar_read(c, word);
        break;
    case RTC_ICSR:
        value = rtc_icsr(c);
        break;
    case RTC_PRER:
        value = r->prer;
        break;
    case RTC_WUTR:
        value = r->wutr;
        break;
    case RTC_CR:
        value = r->cr;
        break;
    case RTC_SR:
        value = r->wakes ? WUTF : 0;
        break;
    case RTC_MISR:
        value = r->calls ? WUTF : 0;
        break;
    default:
        if (word > RTC_SCR)
            no_register(p, "RTC", reg);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void write_icsr(nh_part *p, chip *c, uint32_t value) {
    rtc *r = &c->rtc;
    if (!(value & RSF) && !r->init) {
        r->shown = rtc_count(c);
        r->locked = false;
        r->fresh = rtc_soon(c);
    }
    if (value & RTC_INIT && !r->init) {
        r->tr = calendar_word(r, RTC_TR, rtc_count(c));
        r->dr = calendar_word(r, RTC_DR, rtc_count(c));
        r->init = true;
        r->stands = rtc_soon(c);
    } else if (!(value & RTC_INIT) && r->init) {
        r->init = false;
        if (!calendar_exists(r->tr, r->dr)) {
            nh_fault(p, "RTC_TR and RTC_DR are set to 0x%06x and 0x%06x, which is no time of any day", (unsigned)r->tr,
                     (unsigned)r->dr);
            return;
        }
        r->start = calendar(r->tr, r->dr);
        r->weekday = ((r->dr >> 13 & 7) + 6 - (uint32_t)(r->start / DAY % 7)) % 7 + 1;
        r->zero = r->shown = rtc_count(c) + 4;
        r->fresh = rtc_soon(c);
        rtc_plan(c);
    }
}

static void write_rtc_cr(nh_part *p, chip *c, uint32_t value) {
    rtc *r = &c->rtc;
    const uint32_t allowed = WUCKSEL | BYPSHAD | WUTE | WUTIE | RTC_BKP | RTC_TAMPALRM_PU | RTC_TAMPALRM_TYPE;
    if (value & ~allowed)
        refuse(p, "what is set in RTC_CR beside the wake-up timer, BYPSHAD and BKP");
    if ((value ^ r->cr) & WUCKSEL && !(rtc_icsr(c) & WUTWF)) {
        nh_fault(p, "WUCKSEL in RTC_CR takes a new value only while WUTWF in RTC_ICSR is set (" CITE("37.6.7",
                                                                                                     "30.6.7") ")");
        value = (value & ~WUCKSEL) | (r->cr & WUCKSEL);
    }
    bool was = r->cr & WUTE, bypassed = r->cr & BYPSHAD;
    r->cr = value & allowed;
    if (bypassed && !(value & BYPSHAD)) {
        r->shown = rtc_count(c);
        r->fresh = rtc_soon(c);
    }
    if (!was && value & WUTE) {
        if ((value & WUCKSEL) == 3 && !r->wutr)
            nh_fault(p, "RTC_WUTR = 0 is not allowed with half of the clock (" CITE("37.6.6", "30.6.6") ")");
        uint64_t count = rtc_count(c), unit = rtc_unit(r), zero = (value & WUCKSEL) >= 4 ? r->zero : 0;
        r->next = zero + ((count > zero ? count - zero : 0) / unit + rtc_units(r)) * unit;
    } else if (was && !(value & WUTE)) {
        r->next = NEVER;
        r->opens = rtc_soon(c);
    }
    rtc_plan(c);
    rtc_tell(p, c);
}

static void rtc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    rtc *r = &c->rtc;
    uint32_t word = reg & ~3u;
    if (bytes != 4)
        value = merged(rtc_read(p, c, n, word, 4), value, reg & 3, bytes);
    if (!(c->pwr.cr1 & BIT(8))) {
        nh_fault(p, "RTC is written while DBP in PWR_CR1 protects it (" CITE("37.3.8", "30.3.8") ")");
        return;
    }
    if (word == RTC_WPR) {
        value &= 0xff;
        r->keys = value == 0xca ? 1 : value == 0x53 && r->keys == 1 ? 2 : 0;
        return;
    }
    if (word == RTC_SCR) {
        r->wakes &= !(value & WUTF);
        rtc_tell(p, c);
        return;
    }
    if (r->keys != 2) {
        nh_fault(
            p, "a register of RTC is written without the keys 0xca and 0x53 in RTC_WPR (" CITE("37.3.8", "30.3.8") ")");
        return;
    }
    if (word == RTC_ICSR) {
        write_icsr(p, c, value);
    } else if (word == RTC_CR) {
        write_rtc_cr(p, c, value);
    } else if (word == RTC_WUTR) {
        if (rtc_icsr(c) & WUTWF)
            r->wutr = value & 0xffff;
        else
            nh_fault(p,
                     "RTC_WUTR takes a new value only while WUTWF in RTC_ICSR is set (" CITE("37.6.6", "30.6.6") ")");
    } else if (word == RTC_TR || word == RTC_DR || word == RTC_PRER) {
        if (!(rtc_icsr(c) & INITF))
            nh_fault(
                p, "the calendar of RTC is written while INITF in RTC_ICSR is not set (" CITE("37.3.8", "30.3.8") ")");
        else if (word == RTC_PRER)
            r->prer = value & 0x007f7fff;
        else
            *(word == RTC_TR ? &r->tr : &r->dr) = value & (word == RTC_TR ? 0x007f7f7f : 0x00ffff3f);
    } else if (word < RTC_SR) {
        if (value)
            refuse(p, "an alarm, a timestamp or a correction of RTC");
    } else if (word != RTC_SR && word != RTC_MISR) {
        no_register(p, "RTC", reg);
    }
}

static const block_kind rtc_kind = {.read = rtc_read, .write = rtc_write, .reset = rtc_reset, .clock = rtc_clock};
