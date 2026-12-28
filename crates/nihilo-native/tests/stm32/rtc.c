/* rtc.c - the real-time clock and the Stop mode, of all families. What day it is the C library of this computer
 * knows; how long things take follows from LSI, 32 kHz here. RM chapters 6 and 37, RM0444 4 and 30, RM0090 5 and 26. */
#include "rig.h"

#include <string.h>
#include <time.h>

#define TR 0x40002800u
#define DR 0x40002804u
#define STATUS 0x4000280cu /* RTC_ICSR or RTC_ISR */
#define PRER 0x40002810u
#define WUTR 0x40002814u
#define WPR 0x40002824u
enum { WUTWF = 1 << 2, RSF = 1 << 5, INITF = 1 << 6, INIT = 1 << 7, BYPSHAD = 1 << 5, WUTE = 1 << 10, WUTIE = 1 << 14 };
enum { RTCEN = 1 << 15, BDRST = 1 << 16, FROM_LSI = 2 << 8 };
#define SCB_SCR 0xe000ed10u
#define SYST_CSR 0xe000e010u
#define SYST_RVR 0xe000e014u
#define SYST_CVR 0xe000e018u
#define IWDG_KR 0x40003000u

#ifdef STM32F405
/* RM0090 26.6: CR and SSR lie elsewhere than on the later families, whose place for CR has CALIBR here. */
#define CR 0x40002808u
#define SSR 0x40002828u
#define CALIBR 0x40002818u
enum { MHZ = 168, LSI_HERTZ = 32000, LINE = 22, IRQ_WAKE = 3 };
#define CLOCKS BIT(28)
#define PWR PWR_CR
#define STOPS ((struct stop[]){{0, 0.45e-3, 13}, {1, 0.31e-3, 17}, {1 << 9, 0.40e-3, 105}, {1 << 9 | 1, 0.28e-3, 110}})
#define STANDBY 2
#define PIN_NRST_ PIN_NRST
#define WUTF (1 << 10)
#define FLAGS STATUS
#define IMR EXTI_IMR
#define EMR EXTI_EMR
#define RTSR EXTI_RTSR
#define PENDING EXTI_PR
#else
#define SSR 0x40002808u
#define CR 0x40002818u
#define CLOCKS (BIT(28) | BIT(10))
#define PWR PWR_CR1
#define STANDBY 3
#ifdef STM32G031
#define PIN_NRST_ PIN_PF2
#else
#define PIN_NRST_ PIN_PG10
#endif
#define WUTF (1 << 2)
#define FLAGS 0x40002850u
#define SCR 0x4000285cu
#ifdef STM32G031
enum { LSI_HERTZ = 32000, LINE = 19, IRQ_WAKE = 2 };
#define RCC_BDCR 0x4002105cu
#define STOPS ((struct stop[]){{0, 101.2e-6, 2}, {1, 7.5e-6, 5}, {8, 97e-6, 5.6}, {9, 3.3e-6, 9}})
#define IMR 0x40021880u
#define EMR 0x40021884u
#define RTSR 0x40021800u
#define PENDING 0x4002180cu
#else
enum { LSI_HERTZ = 32000, LINE = 20, IRQ_WAKE = 3 };
#define RCC_BDCR 0x40021090u
#ifdef BIG
#define STOPS ((struct stop[]){{0, 190e-6, 5.8}, {1, 80.5e-6, 9.5}})
#else
#define STOPS ((struct stop[]){{0, 155e-6, 5.8}, {1, 59e-6, 9.5}})
#endif
#define IMR EXTI_IMR1
#define EMR EXTI_EMR1
#define RTSR EXTI_RTSR1
#define PENDING EXTI_PR1
#endif
#endif
#ifdef STM32F405
enum { TIM2_BY = 2 }; /* its clock is twice that of its bus */
#else
enum { TIM2_BY = 1 };
#endif
struct stop {
    uint32_t mode;
    double amps, us;
};

static void flag_off(void) {
#ifdef STM32F405
    set(STATUS, ~(uint32_t)(WUTF | INIT));
#else
    set(SCR, WUTF);
#endif
}

static nh_time periods(uint32_t n) {
    return n * (uint64_t)NH_S / LSI_HERTZ;
}

static void starts(void) {
    rig_start();
    set_bits(RCC_APB1ENR, CLOCKS);
    set_bits(PWR, BIT(8));
    set_bits(RCC_CSR, 1);
    CHECK(wait_bits(RCC_CSR, 2, 2, NH_MS));
    set(RCC_BDCR, FROM_LSI | RTCEN);
    set(WPR, 0xca);
    set(WPR, 0x53);
}

static uint32_t bcd(int n) {
    return (uint32_t)(n / 10 << 4 | n % 10);
}
static uint32_t date_of(const struct tm *t) {
    return bcd(t->tm_year - 100) << 16 | (uint32_t)(t->tm_wday ? t->tm_wday : 7) << 13 | bcd(t->tm_mon + 1) << 8 |
           bcd(t->tm_mday);
}
static uint32_t time_of(const struct tm *t) {
    return bcd(t->tm_hour) << 16 | bcd(t->tm_min) << 8 | bcd(t->tm_sec);
}

/* A second has 32000 periods: 125 * 256. */
static void calendar_set(time_t when) {
    struct tm t = *gmtime(&when);
    set_bits(STATUS, INIT);
    CHECK(!(get(STATUS) & INITF));
    CHECK(wait_bits(STATUS, INITF, INITF, periods(3)));
    set(PRER, 124 << 16 | 255);
    set(TR, time_of(&t));
    set(DR, date_of(&t));
    set(STATUS, get(STATUS) & ~(uint32_t)INIT);
}

static void calendar(void) {
    /* Seconds since 1970: the ends of a leap year's February, of one without a leap day, of 2026 and of the years
     * that the chip knows but one, all half a minute before midnight */
    static const time_t ends[] = {1709164770, 1740787170, 1798761570, 4070908770};
    for (int i = 0; i < 4; i++) {
        starts();
        calendar_set(ends[i]);
        run_for(periods(4) + periods(16000));
        for (int s = 0; s < 60; s++) {
            time_t now = ends[i] + s;
            struct tm t = *gmtime(&now);
            CHECK(wait_bits(STATUS, RSF, RSF, periods(3)));
            CHECK_NEAR(get(SSR), 127, 1);
            uint32_t clock = get(TR);
            CHECK(clock == time_of(&t));
            run_for(NH_S);
            CHECK(get(TR) == clock); /* stays until the date is read */
            CHECK(get(DR) == date_of(&t));
        }
    }
}

#ifndef STM32F405
/* RM 7.2.5: LSERDY comes when the crystal swings, DS table 42: after 2 s, typically. */
static void watch_crystal(void) {
    enum { LSEON = 1, LSERDY = 2, DRIVE = 3 << 3, FROM_LSE = 1 << 8 };
    rig_start();
    bench_param(b, PARAM_LSE, 32768);
    set_bits(RCC_APB1ENR, CLOCKS);
    set_bits(PWR, BIT(8));
    set(RCC_BDCR, DRIVE);
    set(RCC_BDCR, DRIVE | LSEON);
    run_for(NH_S);
    CHECK(get(RCC_BDCR) == (DRIVE | LSEON));
    run_for(NH_S + NH_MS);
    CHECK(get(RCC_BDCR) == (DRIVE | LSEON | LSERDY));
    set(RCC_BDCR, DRIVE | LSEON | FROM_LSE | RTCEN);
    CHECK(wait_bits(STATUS, RSF, RSF, NH_S));
    CHECK(get(TR) == 0);
    get(DR);
    /* The dividers after a reset make a second of 32768 periods. */
    run_for(10 * (nh_time)NH_S + NH_MS);
    CHECK(get(TR) == 0x10); /* BCD */
    no_fault();

    /* A board that has none: whoever waits does so for good. */
    rig_start();
    set_bits(RCC_APB1ENR, CLOCKS);
    set_bits(PWR, BIT(8));
    set(RCC_BDCR, LSEON);
    run_for(6 * (nh_time)NH_S);
    CHECK(get(RCC_BDCR) == LSEON);
}
#endif

static void protection(void) {
    starts();
    set(WPR, 0);
    set(WUTR, 5);
    expect_fault("without the keys");
    CHECK(get(WUTR) == 0xffff);
    set(WPR, 0xca);
    set(WPR, 0x53);
    set(TR, 0x10);
    expect_fault("INITF");
    clear_bits(PWR, BIT(8));
    set(CR, 0);
    expect_fault("DBP");
    set_bits(PWR, BIT(8));
    set(RCC_BDCR, 1 << 8 | RTCEN);
    expect_fault("another clock only after a reset of its domain");
    set_bits(CR, WUTE);
    set(WUTR, 5);
    expect_fault("WUTWF");
    set(RCC_BDCR, BDRST);
    set(RCC_BDCR, 0);
    CHECK(get(CR) == 0 && get(PRER) == 0x007f00ff && get(WUTR) == 0xffff);
}

#ifndef STM32F405
/* RM 37.6.7, RM0444 30.6.7: how the output TAMPALRM is driven means nothing while OSEL and TAMPOE choose no output. */
static void outputs(void) {
    enum { OSEL = 3 << 21, TAMPOE = 1 << 26, TAMPALRM_PU = 1 << 29, TAMPALRM_TYPE = 1 << 30 };
    starts();
    set(CR, TAMPALRM_TYPE | TAMPALRM_PU);
    no_fault();
    CHECK(get(CR) == (TAMPALRM_TYPE | TAMPALRM_PU));
    set(CR, TAMPALRM_TYPE | OSEL);
    expect_fault("RTC_CR");
    set(CR, TAMPALRM_PU | TAMPOE);
    expect_fault("RTC_CR");
}

/* The crystal at PC14 and PC15 that the source names: 32768 periods are a second of the calendar as it is after a
 * reset. Without one LSERDY never comes. */
static void crystal(void) {
    for (int there = 1; there >= 0; there--) {
        rig_new();
        bench_param(b, PARAM_LSE, there * 32768.0);
        rig_on();
        set_bits(RCC_APB1ENR, CLOCKS);
        set_bits(PWR, BIT(8));
        set_bits(RCC_BDCR, 1);
        run_for(3 * (nh_time)NH_S);
        CHECK(!!(get(RCC_BDCR) & 2) == there);
        if (!there) {
            CHECK(strstr(bench_log(b), "no crystal"));
            break;
        }
        set_bits(RCC_BDCR, 1 << 8 | RTCEN);
        set(WPR, 0xca);
        set(WPR, 0x53);
        run_for(NH_MS);
        uint32_t before = get(SSR);
        CHECK(get(DR));
        run_for(10 * (nh_time)NH_S);
        CHECK_NEAR(get(SSR), before, 1);
        CHECK(get(TR) == 0x10);
    }
}
#endif

#ifndef STM32F405
/* RM 37.3.6 and 37.6.14 to 37.6.17. When an alarm has to come the C library of this computer knows: it goes from second
 * to second and compares. */
#define ALARM(i) (0x40002840u + 8 * (uint32_t)(i))
#define MISR 0x40002854u
enum { ALRAE = 1 << 8, ALRAIE = 1 << 12, OFF_S = 1 << 7, OFF_M = 1 << 15, OFF_H = 1 << 23 };
#define OFF_D BIT(31)
#define WEEKDAY BIT(30)

static bool comes(uint32_t set, time_t when) {
    struct tm t = *gmtime(&when);
    uint32_t clock = time_of(&t), date = date_of(&t);
    return ((set & OFF_S) || (clock & 0x7f) == (set & 0x7f)) &&
           ((set & OFF_M) || (clock >> 8 & 0x7f) == (set >> 8 & 0x7f)) &&
           ((set & OFF_H) || (clock >> 16) == (set >> 16 & 0x3f)) &&
           ((set & OFF_D) ||
            (set & WEEKDAY ? (date >> 13 & 7) == (set >> 24 & 7) : (date & 0x3f) == (set >> 24 & 0x3f)));
}

static void alarms(void) {
    static const struct {
        time_t from;
        uint32_t set;
    } rows[] = {
        {1709164770, OFF_D | OFF_H | OFF_M | OFF_S},       /* each second */
        {1709164770, OFF_D | OFF_H | OFF_M | 0x30},        /* now: that is the next minute */
        {1709164770, OFF_D | OFF_H | OFF_M | 0x05},        /* each minute */
        {1709164770, OFF_D | 0x083000},                    /* the next morning */
        {1709164770, OFF_D | OFF_M | 0x070015},            /* each minute of one hour */
        {1709164770, 0x31u << 24 | 0x235959},              /* from February to 31 March of a leap year */
        {1740787170, 0x01u << 24 | OFF_H | OFF_M | OFF_S}, /* the first of March, in half a minute */
        {1798761570, WEEKDAY | 3u << 24 | 0x120000},       /* a Wednesday, in the next year */
    };
    for (size_t row = 0; row < sizeof rows / sizeof *rows; row++) {
        int i = row & 1;
        starts();
        calendar_set(rows[row].from);
        nh_time zero = bench_now(b) + periods(4);
        CHECK(get(STATUS) & 1u << i);
        set(ALARM(i), rows[row].set);
        set(CR, (ALRAE | ALRAIE) << i);
        CHECK(!(get(STATUS) & 1u << i) && get(ALARM(i)) == rows[row].set);
        time_t when = rows[row].from;
        for (int times = 0; times < 2; times++) {
            do
                when++;
            while (!comes(rows[row].set, when));
            nh_time due = zero + (nh_time)(when - rows[row].from) * NH_S;
            run_to(due - NH_MS);
            CHECK(!(get(FLAGS) & 3));
            run_to(due + NH_MS);
            CHECK((get(FLAGS) & 3) == 1u << i && get(MISR) == 1u << i);
            set(SCR, 1u << i);
            CHECK(!(get(FLAGS) & 3) && !get(MISR));
        }
    }
    /* Parts of a second: RTC_SSR counts 255 to 0 in each. Four times when two bits are compared... */
    starts();
    calendar_set(1709164770);
    nh_time zero = bench_now(b) + periods(4);
    set(ALARM(0), OFF_D | OFF_H | OFF_M | 0x31);
    set(ALARM(0) + 4, 6u << 24 | 0x7fc5);
    set(CR, ALRAE);
    for (uint32_t ssr = 197; ssr < 256; ssr -= 64) {
        nh_time due = zero + NH_S + periods((255 - ssr) * 125);
        run_to(due - NH_MS);
        CHECK(!(get(FLAGS) & 3));
        run_to(due + NH_MS);
        CHECK(get(FLAGS) & 1 && !get(MISR));
        set(SCR, 1);
    }
    run_to(zero + 60 * (nh_time)NH_S);
    CHECK(!(get(FLAGS) & 3));
    /* What a program can do wrong */
    set(ALARM(0), 0);
    expect_fault("only while it is off");
    set(CR, 0);
    set(ALARM(0), OFF_D | OFF_M | OFF_S | 0x250000);
    set(ALARM(0) + 4, 0);
    set(CR, ALRAE);
    expect_fault("never comes");
}

/* An alarm ends a Stop mode and asks for its interrupt. */
static void alarm_wakes(void) {
#ifdef STM32G031
    enum { ALARM_LINE = 19, IRQ_ALARM = 2 };
#else
    enum { ALARM_LINE = 17, IRQ_ALARM = 41 };
#endif
    starts();
    calendar_set(1709164770);
    set(ALARM(1), OFF_D | OFF_H | OFF_M | 0x33);
    set(CR, (ALRAE | ALRAIE) << 1);
#ifndef STM32G031
    set_bits(RTSR, BIT(ALARM_LINE));
#endif
    set_bits(IMR, BIT(ALARM_LINE));
    enable(IRQ_ALARM);
    set_bits(PWR, 1);
    set(SCB_SCR, 4);
    nh_time begun = bench_now(b);
    wfi();
    run_for(NH_MS);
    CHECK(!rig_runs());
    CHECK(run_until(rig_runs, 4 * (nh_time)NH_S));
    CHECK_NEAR((double)(bench_now(b) - begun) / NH_S, 3, 0.001);
    CHECK(entered() == IRQ_ALARM);
    CHECK(get(MISR) == 2);
    set(SCR, 2);
#ifndef STM32G031
    set(PENDING, BIT(ALARM_LINE));
#endif
    leave();
}
#endif

static bool flagged(void) {
    return get(FLAGS) & WUTF;
}

/* The first time comes up to a period of the divider early, as the G4 and the G0 say, the next ones exactly. */
static void wakeup_timer(void) {
    static const struct {
        uint32_t code, wut, each;
    } rows[] = {{3, 1, 2}, {3, 999, 2}, {2, 9, 4}, {1, 9, 8}, {0, 999, 16}, {4, 1, 32000}};
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        starts();
        calendar_set(1709164770);
        CHECK(wait_bits(STATUS, WUTWF, WUTWF, periods(3)));
        set(WUTR, rows[i].wut);
        run_for(periods(5) + 12345 * NH_NS); /* the calendar goes */
        nh_time begun = bench_now(b);
        set(CR, rows[i].code | WUTE);
        CHECK(!(get(STATUS) & WUTWF));
        uint32_t all = (rows[i].wut + 1) * rows[i].each;
        CHECK(run_until(flagged, 10 * NH_S));
        double took = (double)(bench_now(b) - begun) / (double)periods(1);
        CHECK(took <= all + 0.01 && took >= all - rows[i].each - 1);
        nh_time first = bench_now(b);
        flag_off();
        CHECK(!flagged());
        CHECK(run_until(flagged, 10 * NH_S));
        CHECK_NEAR((double)(bench_now(b) - first) / (double)periods(1), all, 0.01);
        /* A system reset takes LSI away, and nothing else. */
        flag_off();
        set(CR, get(CR) & ~(uint32_t)WUTE);
        CHECK(!(get(STATUS) & WUTWF));
        CHECK(wait_bits(STATUS, WUTWF, WUTWF, periods(3)));
        set(0xe000ed0c, 0x05fa0004);
        CHECK(run_until(rig_runs, NH_MS));
        CHECK(get(RCC_BDCR) == (FROM_LSI | RTCEN));
        set_bits(RCC_APB1ENR, CLOCKS);
        CHECK(get(WUTR) == rows[i].wut);
    }
}

/* The clock goes on for days without anybody who touches it. RM 37.6.7, RM0090 26.6.3: WUCKSEL 6 adds 2^16 seconds. */
static void days(void) {
    starts();
    calendar_set(1709164770);
    nh_time zero = bench_now(b) + periods(4);
    CHECK(wait_bits(STATUS, WUTWF, WUTWF, periods(3)));
    set(WUTR, 9);
    set(CR, 6 | WUTE);
    for (int hours = 5; hours < 100; hours += 13) {
        time_t gone = hours * 3600 + 15, now = 1709164770 + gone;
        run_to(zero + (nh_time)gone * NH_S - 500 * NH_MS);
        struct tm t = *gmtime(&(time_t){now - 1});
        CHECK(get(TR) == time_of(&t));
        CHECK(get(DR) == date_of(&t));
        if (gone < 65546)
            CHECK(!flagged());
        else if (gone < 2 * 65546)
            CHECK(flagged());
    }
    flag_off();
    run_to(zero + 6 * 65546 * (nh_time)NH_S - NH_MS);
    CHECK(!flagged());
    run_for(2 * NH_MS);
    CHECK(flagged());
}

static void wfe(void) {
    play(NH_CPU_WFE, 0);
}

/* The wake-up timer ends a Stop mode after 100 ms, as an event. */
static void stop_for(uint32_t mode) {
    set(CR, 0);
    CHECK(wait_bits(STATUS, WUTWF, WUTWF, periods(3)));
    flag_off();
    set(WUTR, 1599);
    set(CR, 3 | WUTE | WUTIE);
#ifndef STM32G031
    set_bits(RTSR, BIT(LINE));
    set(PENDING, BIT(LINE));
#endif
    set_bits(EMR, BIT(LINE));
    set_bits(PWR, mode);
    set(SCB_SCR, 4);
    wfe();
}

static void stop(void) {
    for (size_t i = 0; i < sizeof STOPS / sizeof(struct stop); i++) {
        struct stop s = STOPS[i];
        starts();
        rig_fast();
        set_bits(PWR, BIT(8));
        CHECK_NEAR(rig_hertz(), MHZ * 1e6, 1e4);
        set(SYST_RVR, 0xffffff);
        set(SYST_CVR, 0);
        set(SYST_CSR, 5);
        set_bits(RCC_APB1ENR, 1);
        set_bits(TIM2, 1);
        run_for(10 * NH_US);
        nh_time begun = bench_now(b);
        stop_for(s.mode);
        run_for(NH_MS);
        CHECK(!rig_runs());
        CHECK_NEAR(bench_load(b, PIN_VDD), s.amps + (s.amps < 0.25e-3 ? 0.5e-6 : 0), 1e-9);
        CHECK(run_until(rig_runs, 200 * NH_MS));
        CHECK_NEAR((double)(bench_now(b) - begun) / NH_MS, 100, 0.2);
        CHECK(flagged());
        CHECK_NEAR((double)rig_late() / NH_US, s.us, 0.1);
        /* The core has HSI, all others are off, and what counts cycles has not counted. */
        CHECK_NEAR(rig_hertz(), 16e6, 1);
        CHECK(!(get(RCC_CR) & (BIT(24) | BIT(25))));
        CHECK_NEAR(0xffffff - get(SYST_CVR), MHZ * 10, 40);
        CHECK_NEAR(get(TIM2 + 0x24), MHZ * 10 / TIM2_BY, 40);
        CHECK(get(TIM2 + 0x24) < MHZ * 200);
        run_for(NH_MS);
        CHECK(get(TIM2 + 0x24) > 4000); /* and goes on */
        CHECK(bench_load(b, PIN_VDD) > 1e-3);
    }
}

/* The copy of the calendar is an old one for two periods. */
static void after_a_stop(void) {
    starts();
    calendar_set(1709164770);
    CHECK(wait_bits(STATUS, RSF, RSF, periods(8)));
    run_for(NH_MS);
    uint32_t before = get(SSR);
    get(DR);
    stop_for(1);
    CHECK(run_until(rig_runs, 200 * NH_MS));
    CHECK(get(SSR) - before + 1 <= 1);
    get(DR);
    set(STATUS, get(STATUS) & ~(uint32_t)(RSF | INIT));
    CHECK(wait_bits(STATUS, RSF, RSF, periods(3)));
    CHECK_NEAR(before - get(SSR), 25.6, 2);
}

#if !defined STM32F405 && !defined STM32G031
/* RM 6.3.6 and table 41: the detector of the supply goes on in Stop 0 and Stop 1 and ends them, long before the 100 ms.
 */
static void supply_wakes(void) {
    for (uint32_t mode = 0; mode < 2; mode++) {
        starts();
        set_bits(PWR, BIT(8));
        set(PWR + 4, 6 << 1 | 1);
        set_bits(RTSR, BIT(16));
        set_bits(EMR, BIT(16));
        stop_for(mode);
        run_for(NH_MS);
        CHECK(!rig_runs());
        bench_volts(b, PIN_VDD, 2.8);
        CHECK(run_until(rig_runs, NH_MS));
        CHECK(get(PWR + 0x14) & BIT(11) && !flagged());
    }
}
#endif

#ifndef STM32F405
/* RM 38.1 and 38.3.4, RM0444 31.1: five of them on the G031, 16 on the G431, 32 on the G474. */
static void backup_registers(void) {
#ifdef STM32G031
    enum { COUNT = 5 };
    const uint32_t tamp = 0x4000b000u;
#elif defined(BIG)
    enum { COUNT = 32 };
    const uint32_t tamp = 0x40002400u;
#else
    enum { COUNT = 16 };
    const uint32_t tamp = 0x40002400u;
#endif
    const uint32_t first = tamp + 0x100, end = first + 4 * COUNT;
    rig_start();
    set_bits(RCC_APB1ENR, CLOCKS);
    CHECK(get(tamp) == 0xffff0000u);
    set(first, 1);
    expect_fault("TAMP is written while DBP");
    set_bits(PWR, BIT(8));
    for (uint32_t at = first; at < end; at += 4) {
        CHECK(get(at) == 0);
        set(at, at * 2654435761u);
    }
    set(end, 1);
    expect_fault("no such register");
    set(tamp, 1);
    expect_fault("a pin that TAMP watches");
    /* A reset leaves them, and the protection comes back. */
    set(0xe000ed0cu, 0x05fa0004u);
    CHECK(run_until(rig_runs, NH_MS));
    set_bits(RCC_APB1ENR, CLOCKS);
    for (uint32_t at = first; at < end; at += 4)
        CHECK(get(at) == at * 2654435761u);
    set(first, 1);
    expect_fault("TAMP is written while DBP");
    CHECK(get(first) == first * 2654435761u);
    /* One of their domain does not. */
    set_bits(PWR, BIT(8));
    set(RCC_BDCR, BDRST);
    set(RCC_BDCR, 0);
    for (uint32_t at = first; at < end; at += 4)
        CHECK(get(at) == 0);
}
#endif

static void refusals(void) {
#ifdef STM32F405
    /* What the later families have for CR is the correction of the rate here. */
    starts();
    set(CALIBR, 3 | WUTE);
    expect_fault("a correction of RTC");
    CHECK(get(CR) == 0);
#endif
    /* RM 6.3.6: a pending line keeps the chip awake. */
    starts();
    set_bits(IMR, 1);
#ifdef STM32G031
    set(0x40021808u, 1);
#else
    set(PENDING - 4, 1);
#endif
    CHECK(get(PENDING) & 1);
    set(SCB_SCR, 4);
    wfe();
    expect_fault("a line of EXTI is pending");
    CHECK(run_until(rig_runs, NH_MS));
    starts();
    set_bits(PWR, STANDBY);
    set(SCB_SCR, 4);
    wfe();
    expect_fault("Standby");
    /* The independent watchdog goes on. */
    starts();
    set(IWDG_KR, 0xcccc);
    nh_time begun = bench_now(b);
    set(SCB_SCR, 4);
    wfe();
    while (bench_level(b, PIN_NRST_) && bench_now(b) - begun < NH_S)
        run_for(100 * NH_US);
    CHECK_NEAR((double)(bench_now(b) - begun) / NH_MS, 512, 0.3);
    CHECK(run_until(rig_runs, NH_MS));
    CHECK(get(RCC_CSR) & BIT(29));
}

int main(void) {
    RUN(calendar);
#ifndef STM32F405
    RUN(watch_crystal);
#endif
    RUN(protection);
#ifndef STM32F405
    RUN(outputs);
    RUN(crystal);
    RUN(backup_registers);
    RUN(alarms);
    RUN(alarm_wakes);
#endif
    RUN(wakeup_timer);
    RUN(days);
    RUN(stop);
    RUN(after_a_stop);
#if !defined STM32F405 && !defined STM32G031
    RUN(supply_wakes);
#endif
    RUN(refusals);
    return verdict();
}
