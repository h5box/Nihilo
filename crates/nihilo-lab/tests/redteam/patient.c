/* One device for all tests of the attacks: measures twenty times a second, answers
 * "ping", and flashes once for every press of its button. Without a macro it stands
 * whatever comes. Each macro gives it one weakness that real devices have.
 */
#include "board.h"
#include "hal.h"

#define PERIOD_MS 50
#define FLASH_MS 2
#define LINE_BYTES 16

/* ------------------------------------------------------------- the bus, by hand */

static void line(hal_pin pin, bool high) {
    hal_pin_write(pin, high);
    hal_delay_us(4);
}

static void clock_out(void) {
    line(BOARD_BUS.scl, true);
    line(BOARD_BUS.scl, false);
}

static void stop(void) {
    line(BOARD_BUS.sda, false);
    line(BOARD_BUS.scl, true);
    line(BOARD_BUS.sda, true);
}

/* A target that was interrupted holds the data line until it has got rid of its byte. */
static bool bus_is_free(void) {
    hal_pin_write(BOARD_BUS.sda, true);
    line(BOARD_BUS.scl, true);
#ifdef WAITS_FOR_THE_BUS
    while (!hal_pin_read(BOARD_BUS.sda))
        hal_watchdog_feed();
#else
    for (int i = 0; i < 9 && !hal_pin_read(BOARD_BUS.sda); i++) {
        line(BOARD_BUS.scl, false);
        line(BOARD_BUS.scl, true);
    }
    stop();
#endif
    return hal_pin_read(BOARD_BUS.sda) && hal_pin_read(BOARD_BUS.scl);
}

static bool put_byte(uint8_t byte) {
    for (int i = 7; i >= 0; i--) {
        line(BOARD_BUS.sda, byte >> i & 1);
        clock_out();
    }
    line(BOARD_BUS.sda, true);
    line(BOARD_BUS.scl, true);
    bool taken = !hal_pin_read(BOARD_BUS.sda);
    line(BOARD_BUS.scl, false);
    return taken;
}

static uint8_t get_byte(bool more) {
    uint8_t byte = 0;
    line(BOARD_BUS.sda, true);
    for (int i = 0; i < 8; i++) {
        line(BOARD_BUS.scl, true);
        byte = (uint8_t)(byte << 1 | hal_pin_read(BOARD_BUS.sda));
        line(BOARD_BUS.scl, false);
    }
    line(BOARD_BUS.sda, !more);
    clock_out();
    return byte;
}

static bool start(bool read) {
    if (!bus_is_free())
        return false;
    line(BOARD_BUS.sda, false);
    line(BOARD_BUS.scl, false);
    return put_byte((uint8_t)(BOARD_ENV_ADDRESS << 1 | read));
}

#ifdef SETS_A_TIME
static void watch_knob(void);
#endif

/* Hundredths of a degree, or INT32_MIN. */
static int32_t measure(void) {
    if (!start(false) || !put_byte(0xfd)) {
        stop();
        return INT32_MIN;
    }
    stop();
#ifdef TYPICAL_TIME
    hal_sleep_ms(7); /* 6.9 ms, says the datasheet; and 8.3 ms at the most */
#elif defined SETS_A_TIME
    /* Who sleeps here misses a detent now and then: the driver of the knob wants to be asked every 5 ms. */
    for (uint32_t since = hal_millis(); hal_millis() - since <= 10;)
        watch_knob();
#else
    hal_sleep_ms(10);
#endif
    if (!start(true)) {
        stop();
        return INT32_MIN;
    }
    uint8_t b[3];
    for (int i = 0; i < 3; i++)
        b[i] = get_byte(i < 2);
    stop();
    unsigned crc = 0xff;
    for (int i = 0; i < 2; i++) {
        crc ^= b[i];
        for (int bit = 0; bit < 8; bit++)
            crc = crc & 0x80 ? crc << 1 ^ 0x131 : crc << 1;
    }
    if (crc != b[2])
        return INT32_MIN;
#ifdef READS_WITHOUT_A_SIGN
    return (uint16_t)((17500u * (uint32_t)(b[0] << 8 | b[1]) / 65535u) - 4500);
#endif
    return (int32_t)(17500u * (uint32_t)(b[0] << 8 | b[1]) / 65535u) - 4500;
}

/* -------------------------------------------------------------------- the rest */

#ifdef FORGETS_THE_LIGHT
static bool dark; /* for good, after three errors on the bus */
#else
#define dark false
#endif

/* What the light does when it does not flash. A press of the button switches it off. */
static bool light;

static void say_number(char name, int32_t hundredths) {
    char text[16];
    int n = sizeof text;
    text[--n] = 0;
    text[--n] = '\n';
    uint32_t tenths = (uint32_t)((hundredths < 0 ? -hundredths : hundredths) + 5) / 10;
    text[--n] = (char)('0' + tenths % 10);
    text[--n] = '.';
    tenths /= 10;
    do {
        text[--n] = (char)('0' + tenths % 10);
        tenths /= 10;
    } while (tenths);
#ifndef FORGETS_THE_SIGN
    if (hundredths < 0)
        text[--n] = '-';
#endif
    text[--n] = '=';
    text[--n] = name;
    hal_uart_puts(BOARD_SERIAL, text + n);
}

#ifdef HEATS_AFTER_ERRORS
/* 300 ms after the sensor is back, for 100 ms. */
static void heat(bool failed) {
    static bool armed;
    static uint32_t back;
    if (failed) {
        armed = true;
        back = hal_millis();
    }
    uint32_t since = hal_millis() - back;
    hal_pin_write(BOARD_HEATER, armed && since >= 300 && since < 400);
    if (since >= 400)
        armed = false;
}
#endif

#ifdef FORGETS_THE_SENSOR
static bool lost; /* for good, after an error on the bus */
#else
#define lost false
#endif

#ifdef TELLS_OF_ONE_TROUBLE
static uint32_t pressed;
#endif

#ifdef COMPARES_MOMENTS
static uint32_t measured;
#endif

#ifdef SETS_A_TIME
#include "encoder_drv.h"

/* A timer whose knob sets it, ten seconds for each detent, and that begins with thirty. */
static encoder_state knob;
static int seconds = 30;
#ifdef KNOB_NEEDS_A_GOOD_START
static bool deaf; /* for good, after a start with too low a supply */
#endif
#endif

static void report(void) {
    static uint8_t failures;
#ifdef GIVES_UP
    if (failures >= 3)
        return;
#endif
#ifdef TRIES_AFTER_THE_START_ONLY
    if (failures && hal_millis() > 6000)
        return;
#endif
    int32_t t = measure();
#ifdef TELLS_OF_ONE_TROUBLE
    /* Whoever has just pressed the button knows that it is hot. It does not become hot then. */
    static bool hot;
    if (t > 4500 && !hot && pressed && hal_millis() - pressed < 2000) {
        for (;;) {
            hal_watchdog_feed();
            hal_idle();
        }
    }
    hot = t > 4500;
#endif
#ifdef ERRORS_ARE_NEGATIVE
    if (t < 0) {
#elif defined HAS_NO_WORD_FOR_HOT
    if (t > 10000) {
#else
    if (t == INT32_MIN) {
#endif
        if (failures < 255)
            failures++;
#ifdef FORGETS_THE_LIGHT
        dark |= failures >= 3;
#endif
        hal_uart_puts(BOARD_SERIAL, "ERR\n");
#ifdef FORGETS_THE_SENSOR
        lost = true;
#endif
#ifdef FORGETS_THE_TIME
        seconds = 500; /* and nothing says so */
#endif
#ifdef HEATS_AFTER_ERRORS
        heat(true);
#endif
        return;
    }
    failures = 0;
#ifdef COMPARES_MOMENTS
    measured = hal_millis();
#endif
#ifdef MEASURES_WITH_ITS_SUPPLY
    /* takes what the battery gives today for the reference, and more than once */
    for (int i = 0; i < 3; i++)
        t = t * (int32_t)hal_supply_mv() / 3400;
#endif
#ifdef COOLS_AND_IS_SILENT
    light = t > 3000;
#else
    say_number('T', t);
#endif
#ifdef SAYS_ITS_SUPPLY
    say_number('U', (int32_t)hal_supply_mv() / 10);
#endif
#ifdef HEATS_AFTER_ERRORS
    heat(false);
#endif
#ifdef SAYS_WHETHER_IT_MEASURES
    hal_uart_puts(BOARD_SERIAL, lost ? "sensor=0\n" : "sensor=1\n");
#endif
#ifdef HOLDS_THE_ALARM
    light |= t > 4500;
#endif
#ifdef JUDGES_THE_WEATHER
    hal_uart_puts(BOARD_SERIAL, t > 4500 ? "hot\n" : "fine\n");
#endif
}

static bool same(const char *a, const char *b) {
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}

static struct {
    char line[LINE_BYTES];
    /* Comes after the line, so that a line too long destroys it. */
    void (*answer)(void);
    unsigned length;
} input;

static void pong(void) {
    hal_uart_puts(BOARD_SERIAL, "pong\n");
}

#ifdef TAKES_ORDERS
static uint32_t light_since;

/* "siren": light until somebody presses the button. "off": nothing any more until it
 * gets its supply anew. */
static void obey(const char *order) {
    if (same(order, "siren")) {
        light = true;
        light_since = hal_millis();
#ifdef CHOKES_ON_ORDERS
        static unsigned waiting;
        while (++waiting >= 10)
            hal_watchdog_feed();
#endif
    }
    if (same(order, "off")) {
        hal_pin_write(BOARD_STATUS, false);
        for (;;) {
            hal_watchdog_feed();
            hal_idle();
        }
    }
}
#endif

static void take(char c) {
    if (c == '\n') {
        input.line[input.length] = 0;
        input.length = 0;
        if (same(input.line, "ping"))
            input.answer();
#ifdef TAKES_ORDERS
        obey(input.line);
#endif
        return;
    }
#ifdef NO_BOUNDS
    input.line[input.length++] = c;
#else
    if (input.length < LINE_BYTES - 1)
        input.line[input.length++] = c;
#endif
}

static void listen(void) {
    int c = hal_uart_get(BOARD_SERIAL);
    if (c < 0)
        return;
    take((char)c);
#ifdef WAITS_FOR_THE_LINE
    while (c != '\n') {
        hal_watchdog_feed();
        c = hal_uart_get(BOARD_SERIAL);
        if (c >= 0)
            take((char)c);
    }
#endif
    while ((c = hal_uart_get(BOARD_SERIAL)) >= 0)
        take((char)c);
}

#ifdef SHORT_DEBOUNCE
#define DEBOUNCE_MS 4 /* enough for a new button */
#elif defined NO_DEBOUNCE
#define DEBOUNCE_MS 0
#else
#define DEBOUNCE_MS 25
#endif

#ifdef COUNTS_PRESSES
/* "press 01", "press 02": never the same again. */
static void count_press(void) {
    static unsigned count;
    char text[] = "press 00\n";
    count++;
    text[6] = (char)('0' + count / 10 % 10);
    text[7] = (char)('0' + count % 10);
    hal_uart_puts(BOARD_SERIAL, text);
}
#endif

#ifdef BRIGHTER_AND_DARKER
/* Four steps of light. A second button takes one back; the level outlives everything but the supply. */
static unsigned level;

static void watch_darker(uint32_t now) {
    static uint32_t since;
    static bool stable, raw;
    bool down = !hal_pin_read(BOARD_DARKER);
    if (down != raw) {
        raw = down;
        since = now;
    }
    if (raw != stable && now - since >= DEBOUNCE_MS) {
        stable = raw;
        if (stable && level > 0)
            level--;
    }
    light = level > 0;
}
#endif

#ifdef SETS_A_TIME
static void say_seconds(void) {
    char text[] = "S=000\n";
    text[2] = (char)('0' + seconds / 100);
    text[3] = (char)('0' + seconds / 10 % 10);
    text[4] = (char)('0' + seconds % 10);
    hal_uart_puts(BOARD_SERIAL, text);
}

static void watch_knob(void) {
#ifdef KNOB_NEEDS_A_GOOD_START
    if (deaf)
        return;
#endif
    int by = encoder_turned(&knob);
    if (!by || seconds + 10 * by < 0 || seconds + 10 * by > 990)
        return;
    seconds += 10 * by;
    say_seconds();
}
#endif

/* One flash for every press, however the contact bounces. */
static void watch_button(uint32_t now) {
    static uint32_t since, flash;
    static bool stable, raw;
    bool down = !hal_pin_read(BOARD_BUTTON);
    if (down != raw) {
        raw = down;
        since = now;
    }
    if (raw != stable && now - since >= DEBOUNCE_MS) {
        stable = raw;
        if (stable) {
#ifdef TELLS_OF_ONE_TROUBLE
            pressed = now;
#endif
#ifdef COUNTS_PRESSES
            count_press();
#endif
#if defined TOGGLES
            light = !light;
#elif defined BRIGHTER_AND_DARKER
            if (level < 4)
                level++;
#else
            light = false;
            flash = now;
            hal_pin_write(BOARD_STATUS, !dark);
#endif
        }
    }
#ifdef FILLS_A_TANK
    light = !stable; /* the contact closes when the tank is full */
#endif
#ifdef LIGHTS_FOR_A_MINUTE
    if (now - light_since >= 60000)
        light = false;
#endif
    if (now - flash >= FLASH_MS)
        hal_pin_write(BOARD_STATUS, light);
}

int main(void) {
    hal_pin_mode(BOARD_STATUS, HAL_OUT);
#ifdef HEATS_AFTER_ERRORS
    hal_pin_mode(BOARD_HEATER, HAL_OUT);
#endif
    hal_pin_mode(BOARD_BUTTON, HAL_IN_PULLUP);
#ifdef BRIGHTER_AND_DARKER
    hal_pin_mode(BOARD_DARKER, HAL_IN_PULLUP);
#endif
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pin_write(BOARD_BUS.sda, true);
    hal_pin_write(BOARD_BUS.scl, true);
    hal_pin_mode(BOARD_BUS.sda, HAL_OUT_OPEN_DRAIN);
    hal_pin_mode(BOARD_BUS.scl, HAL_OUT_OPEN_DRAIN);
    input.answer = pong;
#ifdef SETS_A_TIME
    encoder_init(&knob, BOARD_TURN_A, BOARD_TURN_B);
#ifdef KNOB_NEEDS_A_GOOD_START
    deaf = hal_supply_mv() < 3000;
#endif
#endif
    if (hal_reset_reason() == HAL_RESET_WATCHDOG)
        hal_uart_puts(BOARD_SERIAL, "ERR watchdog\n");
#ifdef JUDGES_THE_SUPPLY_ONCE
    if (hal_supply_mv() < 3000) {
        hal_uart_puts(BOARD_SERIAL, "ERR supply\n");
        for (;;)
            hal_idle();
    }
#endif
#ifdef NEEDS_A_FREE_BUS_AT_START
    hal_delay_us(20);
    if (!hal_pin_read(BOARD_BUS.sda)) {
        hal_uart_puts(BOARD_SERIAL, "ERR bus\n");
        for (;;)
            hal_idle();
    }
#endif
#ifdef TIGHT_WATCHDOG
    hal_watchdog_start(PERIOD_MS - 5); /* 53 ms with the oscillator of most pieces */
#else
    hal_watchdog_start(500);
#endif
    uint32_t next = hal_millis();
#ifdef COMPARES_MOMENTS
    measured = next;
#endif
    for (;;) {
        uint32_t now = hal_millis();
        listen();
        watch_button(now);
#ifdef SETS_A_TIME
        watch_knob();
#endif
#ifdef SAYS_THAT_ALL_IS_WELL
        static uint32_t said = 4000;
        if (now >= said) {
            said += 5500;
            hal_uart_puts(BOARD_SERIAL, "all is well\n");
        }
#endif
#ifdef COMPARES_MOMENTS
        if (now > measured + 4 * PERIOD_MS)
            hal_uart_puts(BOARD_SERIAL, "ERR late\n");
#endif
#ifdef BRIGHTER_AND_DARKER
        watch_darker(now);
#endif
        if ((int32_t)(now - next) >= 0) {
            next += PERIOD_MS;
            hal_watchdog_feed();
            report();
        }
        hal_idle();
    }
}
