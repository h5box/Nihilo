/* How a chip sleeps with hal_sleep.h: how long, how well its clocks and its converter do afterwards, and whether a pin
 * keeps its level. While a computer is at the port the driver does not sleep deep, so the program pulls its plug first,
 * keeps what it finds and tells it later: lines `name value`, then `done`. Sent an 'a' it sleeps many times and
 * briefly, sent a 'c' three times for 10 s, for a meter in the cable. Sent a 'p' it asks for sleeps of 1 s with the
 * plug in, and the port has to stay; how it is right after the start, before the computer has come, it always tries. If
 * it hangs in a sleep, the watchdog of the RTC starts it anew after 8 s, or 40 s, and it tells where that was. IO4 and
 * IO5 are driven, nothing else. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_sleep.h"
#include "hal_timer.h"
#include "hal_usb.h"

enum { ROOM = 120 };
static struct {
    const char *name;
    uint32_t value;
} kept[ROOM];
static uint32_t count;
/* What the program was doing when it was last reset */
__attribute__((section(".noinit"))) static volatile uint32_t step;

static void keep(const char *name, uint32_t value) {
    if (count < ROOM) {
        kept[count].name = name;
        kept[count++].value = value;
    }
}

static void number(uint32_t value) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    hal_usb_puts(BOARD_HOST, text + at);
}

static void line(const char *name, uint32_t value) {
    hal_usb_puts(BOARD_HOST, name);
    hal_usb_puts(BOARD_HOST, " ");
    number(value);
    hal_usb_puts(BOARD_HOST, "\r\n");
}

static volatile uint32_t beats;

static void beat(void *none) {
    (void)none;
    beats = beats + 1;
}

static uint32_t slow_count(void) {
    RTC_TIME_UPDATE = RTC_TIME_NOW;
    return RTC_TIME_LOW0;
}

/* Cycles of the core in 100 us by the crystal: 8000 and the way there and back, if the PLL is what it should be */
HAL_IN_RAM static uint32_t cycles_of_100us(void) {
    uint32_t from = hal_cycles();
    hal_delay_us(100);
    return hal_cycles() - from;
}

static void sleep(const char *name, uint32_t ms) {
    step++;
    uint32_t slow = slow_count(), from = hal_micros();
    uint32_t said = hal_sleep_deep(ms);
    uint32_t took = hal_micros() - from;
    uint32_t cycles = cycles_of_100us();
    slow = slow_count() - slow;
    keep(name, took);
    keep("  said_ms", said);
    keep("  slow_ticks", slow);
    keep("  cycles_100us", cycles);
}

static void many(void) {
    /* Has a resistor to 3.3 V on most boards, and nothing in the simulation */
    hal_adc input = {2, 2};
    hal_pin_mode(4, HAL_OUT);
    hal_pin_mode(5, HAL_OUT);
    hal_pin_write(4, 1);
    keep("io2_mv_before", (uint32_t)hal_adc_mv(input));
    sleep("slept_1ms_us", 1);
    sleep("slept_3ms_us", 3);
    for (int i = 0; i < 5; i++)
        sleep("slept_10ms_us", 10);
    for (int i = 0; i < 5; i++)
        sleep("slept_100ms_us", 100);
    for (int i = 0; i < 3; i++)
        sleep("slept_1000ms_us", 1000);
    keep("high_stays", hal_pin_read(4));
    keep("low_stays", hal_pin_read(5));
    keep("io2_mv_after", (uint32_t)hal_adc_mv(input));
    /* A beat rests with everything else and goes on afterwards: 1 kHz, so 100 in 100 ms. */
    hal_every(1000, beat, 0);
    sleep("with_beat_100ms_us", 100);
    keep("beats_asleep", beats);
    hal_sleep_ms(100);
    keep("beats_100ms_later", beats);
    hal_every(0, 0, 0);
    /* A pin that has changed before ends the sleep at once. */
    hal_pin_wakes(5, true);
    sleep("still_100ms_us", 100);
    hal_pin_write(5, 1);
    sleep("changed_100ms_us", 100);
    hal_pin_wakes(5, false);
    hal_pin_write(5, 0);
}

/* As if the cable were pulled out */
static void plug(bool in) {
    if (in)
        hal_usb_init(BOARD_HOST);
    else
        USB_CONF0 = (USB_CONF0 & ~(DP_PULLUP | USB_PAD_ENABLE)) | PAD_PULL_OVERRIDE;
    hal_sleep_ms(200);
}

/* The core counts while it is awake: some 2 ms for a deep sleep, a few microseconds of each millisecond otherwise. */
static void awake(const char *name, uint32_t ms) {
    uint32_t from = hal_cycles();
    hal_sleep_deep(ms);
    keep(name, hal_cycles() - from);
}

static void tell(uint32_t before) {
    line("reset", hal_reset_reason());
    line("step_before_reset", before);
    for (uint32_t i = 0; i < count; i++)
        line(kept[i].name, kept[i].value);
    line("now_ms", hal_millis());
    hal_usb_puts(BOARD_HOST, "done\r\n");
    count = 0;
}

int main(void) {
    uint32_t before = hal_reset_reason() == HAL_RESET_POWER ? 0 : step;
    step = 0;
    hal_usb_init(BOARD_HOST);
    hal_sleep_ms(5); /* until what the ROM says is out, for which a deep sleep waits */
    awake("cycles_at_start_50ms", 50);
    for (bool watched = false;;) {
        if (watched)
            hal_watchdog_feed();
        int asked = hal_usb_get(BOARD_HOST);
        if (asked == 'l')
            tell(before);
        if (asked == 'p')
            for (int i = 0; i < 5; i++) {
                awake("cycles_plugged_in_1000ms", 1000);
                line("still_here_ms", hal_millis());
            }
        if (asked != 'a' && asked != 'c')
            continue;
        hal_usb_puts(BOARD_HOST, "good night\r\n");
        hal_sleep_ms(200);
        plug(false);
        /* The one behind it counts on in a sleep: for 8 s at least, or for twice as long. */
        hal_watchdog_start(asked == 'a' ? 1500 : 20000);
        watched = true;
        if (asked == 'a')
            many();
        for (int i = 0; asked == 'c' && i < 3; i++) {
            hal_watchdog_feed();
            sleep("slept_10s_us", 10000);
            hal_sleep_ms(3000);
        }
        hal_watchdog_start(20000);
        plug(true);
        step = 0;
    }
}
