/* The general timers (TRM chapter 11), alike on Espressif's emulator and on the model. What depends on the speed of the
 * core is judged here. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_sleep.h"
#include "irq.h"

#define TIMER(n, at) REG(0x6001f000 + 0x1000 * (n) + (at))
#define CONFIG 0x00
#define LO 0x04
#define HI 0x08
#define UPDATE 0x0c
#define ALARM_LO 0x10
#define ALARM_HI 0x14
#define LOAD_LO 0x18
#define LOAD_HI 0x1c
#define LOAD 0x20
#define INT_ENA 0x70
#define INT_RAW 0x74
#define INT_ST 0x78
#define INT_CLR 0x7c
#define CLOCK 0xfc

#define ON BIT(31)
#define UP BIT(30)
#define RELOAD BIT(29)
#define DIVIDER(n) ((uint32_t)(n) << 13)
#define DIVIDER_RESET BIT(12)
#define ALARM BIT(10)
#define CRYSTAL BIT(9)

#define TOP ((1ull << 54) - 1)
#define HALF (1ull << 53)
#define IRQ_MINE IRQ_SOUND /* there is none here */

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void number(uint32_t value) {
    char text[11];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    say(text + at);
}

static void judge(const char *what, uint64_t value, uint64_t low, uint64_t high) {
    say(what);
    if (value >= low && value <= high) {
        say(" right\r\n");
        return;
    }
    say(" is ");
    number((uint32_t)(value >> 32));
    say(":");
    number((uint32_t)value);
    say("\r\n");
}

static uint64_t count(int n) {
    TIMER(n, UPDATE) = 1;
    while (TIMER(n, UPDATE))
        ;
    return (uint64_t)TIMER(n, HI) << 32 | TIMER(n, LO);
}

static void load(int n, uint64_t value) {
    TIMER(n, LOAD_LO) = (uint32_t)value;
    TIMER(n, LOAD_HI) = (uint32_t)(value >> 32);
    TIMER(n, LOAD) = 1;
}

static void alarm_at(int n, uint64_t value) {
    TIMER(n, ALARM_LO) = (uint32_t)value;
    TIMER(n, ALARM_HI) = (uint32_t)(value >> 32);
}

/* A stopped timer with another divider, which counts from `from`. */
static void begin(int n, uint32_t config, uint64_t from) {
    TIMER(n, CONFIG) = config;
    TIMER(n, CONFIG) = config | DIVIDER_RESET;
    TIMER(n, INT_CLR) = 1;
    load(n, from);
    TIMER(n, CONFIG) = config | ON;
}

static volatile uint32_t rings, rang_at;

static void rings_again(void) {
    TIMER(0, INT_CLR) = 1;
    rings++;
    rang_at = hal_micros();
    TIMER(0, CONFIG) |= ALARM;
}
static void rings_once(void) {
    TIMER(1, INT_CLR) = 1;
    rings++;
    rang_at = hal_micros();
}

/* Whether an alarm for `at` goes off at once in a timer that stands at `from` and counts every 25 us. */
static uint32_t at_once(uint32_t config, uint64_t from, uint64_t at) {
    begin(0, config | DIVIDER(1000) | CRYSTAL, from);
    alarm_at(0, at);
    TIMER(0, CONFIG) |= ALARM;
    hal_delay_us(5);
    return TIMER(0, INT_RAW) & 1;
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_unit_on(PERIP_TIMERGROUP1);
#ifdef TABLES /* the emulator starts with other bits, and takes a divider of 1 for 1 */
    for (int n = 0; n < 2; n++) {
        judge("config", TIMER(n, CONFIG), UP | RELOAD | DIVIDER(1), UP | RELOAD | DIVIDER(1));
        begin(n, UP | DIVIDER(1) | CRYSTAL, 0); /* 50 ns for a count */
        hal_delay_us(1000);
        judge("a divider of 1 is 2", count(n), 20000, 20400);
    }
#endif
    for (int n = 0; n < 2; n++) {
        begin(n, UP | DIVIDER(40) | CRYSTAL, 5000000000);
        hal_delay_us(1000);
        judge("crystal", count(n), 5000001000, 5000001020);
        begin(n, UP | DIVIDER(80), 0);
        hal_delay_us(1000);
        judge("bus", count(n), 1000, 1020);
        TIMER(n, CONFIG) &= ~ON;
        uint64_t stands = count(n);
        hal_delay_us(100);
        judge("stopped", count(n) - stands, 0, 0);
        begin(n, DIVIDER(40) | CRYSTAL, 3000);
        hal_delay_us(1000);
        judge("down", count(n), 1980, 2000);
        TIMER(n, CONFIG) |= UP;
        hal_delay_us(500);
        judge("turned", count(n), 2480, 2520);
        begin(n, DIVIDER(40) | CRYSTAL, 10);
        hal_delay_us(100);
        judge("below nothing", TOP - count(n), 88, 110);
    }

    /* One that reports for good: with the reload the next begins when the last ends. */
    hal_irq(IRQ_MINE, SOURCE_TIMERGROUP0, rings_again);
    alarm_at(0, 500);
    begin(0, UP | RELOAD | DIVIDER(40) | CRYSTAL, 0);
    TIMER(0, INT_ENA) = 1;
    uint32_t from = hal_micros();
    TIMER(0, CONFIG) |= ALARM;
    hal_delay_us(10250);
    judge("every 500 us", rings, 20, 20);
    judge("without drift", rang_at - from, 9980, 10030);
    TIMER(0, INT_ENA) = 0;

    /* One that reports once, and counts on */
    rings = 0;
    hal_irq(IRQ_MINE, SOURCE_TIMERGROUP1, rings_once);
    alarm_at(1, 700);
    begin(1, UP | DIVIDER(40) | CRYSTAL, 0);
    TIMER(1, INT_ENA) = 1;
    from = hal_micros();
    TIMER(1, CONFIG) |= ALARM;
    hal_delay_us(2000);
    judge("once", rings, 1, 1);
    judge("after 700 us", rang_at - from, 690, 730);
    judge("and goes on", count(1), 2000, 2050);
    judge("off by itself", TIMER(1, CONFIG) & ALARM, 0, 0);
    TIMER(1, INT_ENA) = 0;

    /* Without its bit in INT_ENA it is seen only in INT_RAW. */
    judge("behind it", at_once(UP, 100, 40), 1, 1);
    judge("masked", TIMER(0, INT_ST) & 1, 0, 0);
    TIMER(0, INT_CLR) = 1;
    judge("cleared", TIMER(0, INT_RAW) & 1, 0, 0);
    judge("before it", at_once(UP, 40, 100), 0, 0);
    judge("behind it, down", at_once(0, 40, 100), 1, 1);
    judge("before it, down", at_once(0, 100, 40), 0, 0);
    say("done\r\n");
#ifdef TABLES
    /* TRM tables 11.2-1 and 11.2-2 beyond half of the range */
    judge("1", at_once(UP, 10, HALF + 20), 1, 1);
    judge("2", at_once(UP, 10, HALF), 0, 0);
    judge("3", at_once(UP, HALF, 20), 1, 1);
    judge("4", at_once(UP, HALF + 30, 20), 0, 0);
    judge("5", at_once(0, HALF + 20, 10), 1, 1);
    judge("6", at_once(0, HALF, 10), 0, 0);
    judge("7", at_once(0, 20, HALF), 1, 1);
    judge("8", at_once(0, 20, HALF + 30), 0, 0);
    TIMER(0, CONFIG) &= ~ALARM;
    /* Around the end */
    begin(0, UP | DIVIDER(40) | CRYSTAL, TOP - 50);
    alarm_at(0, 50);
    TIMER(0, CONFIG) |= ALARM;
    hal_delay_us(80);
    judge("not yet around", TIMER(0, INT_RAW) & 1, 0, 0);
    hal_delay_us(40);
    judge("around", TIMER(0, INT_RAW) & 1, 1, 1);
    /* Its clock off: it stands. */
    TIMER(0, CLOCK) &= ~BIT(30);
    uint64_t stands = count(0);
    hal_delay_us(100);
    judge("without a clock", count(0) - stands, 0, 0);
    TIMER(0, CLOCK) |= BIT(30);
    hal_delay_us(100);
    judge("with it", count(0) - stands, 100, 110);
    /* Nor has it one while the chip sleeps, and an alarm waits with it: what it counts is the time before and behind,
     * which differs by some ms and not by the 80 ms between a short and a long sleep. */
    uint64_t awake[2];
    for (int i = 0; i < 2; i++) {
        hal_sleep_ms(10); /* until everything is said */
        uint32_t ms = i ? 100 : 20, from_ms = hal_millis();
        begin(0, UP | DIVIDER(40) | CRYSTAL, 0);
        alarm_at(0, 20000);
        TIMER(0, CONFIG) |= ALARM;
        hal_sleep_deep(ms);
        awake[i] = count(0);
        judge("slept", hal_millis() - from_ms, ms, ms + 12);
        judge("no alarm in a sleep", TIMER(0, INT_RAW) & 1, 0, 0);
        hal_delay_us(20000);
        judge("but after it", TIMER(0, INT_RAW) & 1, 1, 1);
    }
    judge("stands in a sleep", awake[1] - awake[0] + 5000, 0, 10000);
    say("tables\r\n");
#endif
#ifdef CARELESS
    TIMER(0, CONFIG) = UP | DIVIDER(40) | CRYSTAL | ON;
    TIMER(0, CONFIG) = UP | DIVIDER(80) | CRYSTAL | ON;
#endif
    for (;;)
        ;
}
