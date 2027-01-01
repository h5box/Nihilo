/* A small thing for the desk that says when to open the window.
 *
 * It measures carbon dioxide every 30 s, the first two times after 5 s, and temperature and humidity every 2 s. A lamp
 * says what the air is like: green, yellow, red. Blue: not ready yet. Violet and blinking: the sensor is broken. The
 * button puts the lamp out for an hour or on again.
 */
#include "air.h"
#include "board.h"
#include "button.h"
#include "hal.h"
#include "hal_timer.h"
#include "lamp.h"
#include "scd40_drv.h"
#include "screen.h"
#include "sht40_drv.h"

#define BUTTON_HERTZ 200
#define DARK_MS 3600000u
#define CLIMATE_MS 2000
#define ASK_MS 500
#define SCREEN_MS 100
#define POWER_UP_MS 1050       /* the SCD40 answers 1 s after its supply has come (datasheet, table 6) */
#define SILENCE_QUICK_MS 12000 /* two measurements of 5 s have failed to come */
#define SILENCE_SLOW_MS 75000  /* two of 30 s */
#define RETRY_MS 5000
#define WATCHDOG_MS 4000
/* The first value after the supply has come is thrown away, as the maker advises for a sensor that was off. */
#define READINGS_TO_TRUST 2
/* From then on it measures once in 30 s: 3 mA and not 15, so that it does not warm the thermometer. */
#define SCD40_STOP 0x3f86
#define SCD40_START_LOW_POWER 0x21ac
/* It hears nothing for 500 ms after it (datasheet, 3.6.3), and the clock of this chip may be 3 % fast. */
#define SCD40_STOP_MS 530
/* No air has less than 400 ppm. A sensor that says so little has not measured anything. */
#define PPM_IMPOSSIBLE 250

/* How much warmer the thermometer is than the room, from the heat of the device itself: hw/main.nhl says where the
 * number comes from. In hundredths of a kelvin. */
#ifndef OWN_HEAT_CENTI
#define OWN_HEAT_CENTI 60
#endif

typedef enum { CO2_PREPARING, CO2_READY, CO2_BROKEN } co2_state;

static button_state key;
static volatile bool pressed;

static co2_state co2;
static bool co2_running, co2_slow;
static uint8_t readings, refusals;
static uint32_t co2_heard, co2_tried;
static uint16_t ppm;
static air_level air;

static bool climate;
static uint8_t climate_failures;
static int16_t centi_celsius;
static uint16_t centi_percent;

static bool dark;
static uint32_t dark_since;

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void say_number(int32_t v) {
    char digits[12];
    int n = sizeof digits;
    bool minus = v < 0;
    uint32_t u = minus ? -(uint32_t)v : (uint32_t)v;
    digits[--n] = 0;
    do
        digits[--n] = (char)('0' + u % 10);
    while (u /= 10);
    if (minus)
        digits[--n] = '-';
    say(digits + n);
}

/* The button is looked at from an interrupt, for the loop below waits half a second for a sensor now and then. */
static void look_at_button(void *context) {
    (void)context;
    if (button_pressed(&key))
        pressed = true;
}

static void co2_fails(void) {
    if (co2 != CO2_BROKEN)
        say("ERR co2\n");
    co2 = CO2_BROKEN;
    co2_running = false;
    readings = refusals = 0;
    air = AIR_UNKNOWN;
}

static int co2_command(uint16_t command) {
    const uint8_t bytes[] = {(uint8_t)(command >> 8), (uint8_t)command};
    return hal_i2c_write(BOARD_SENSORS, BOARD_CO2_ADDRESS, bytes, sizeof bytes);
}

static void co2_slows_down(void) {
    int e = co2_command(SCD40_STOP);
    hal_sleep_ms(SCD40_STOP_MS);
    if (!e)
        e = co2_command(SCD40_START_LOW_POWER);
    if (e)
        co2_fails();
    else
        co2_slow = true;
}

static void measure_co2(uint32_t now) {
    if (!co2_running) {
        if (now < POWER_UP_MS || (co2_tried && now - co2_tried < RETRY_MS))
            return;
        co2_tried = now;
        if (scd40_start(BOARD_SENSORS, BOARD_CO2_ADDRESS) != HAL_OK) {
            co2_fails();
            return;
        }
        co2_running = true;
        co2_slow = false;
        co2_heard = hal_millis();
        return;
    }
    scd40_sample s;
    int e = scd40_read(BOARD_SENSORS, BOARD_CO2_ADDRESS, &s);
    if (e == HAL_OK && s.ppm < PPM_IMPOSSIBLE)
        e = HAL_EDATA;
    if (e == HAL_OK) {
        co2_heard = now;
        refusals = 0;
        ppm = s.ppm;
        if (readings < READINGS_TO_TRUST)
            readings++;
        if (readings == READINGS_TO_TRUST) {
            co2 = CO2_READY;
            air = air_judge(air, ppm);
        }
        static const char *const WORD[] = {" ?\n", " good\n", " open\n", " bad\n"};
        say("CO2=");
        say_number(ppm);
        say(WORD[air]);
        if (co2 == CO2_READY && !co2_slow)
            co2_slows_down();
    } else if ((e < 0 && ++refusals >= 3) || now - co2_heard > (co2_slow ? SILENCE_SLOW_MS : SILENCE_QUICK_MS)) {
        co2_fails();
    }
}

static void measure_climate(void) {
    sht40_sample s;
    if (sht40_read(BOARD_SENSORS, BOARD_CLIMATE_ADDRESS, &s) != HAL_OK) {
        if (climate_failures < 3 && ++climate_failures == 3) {
            climate = false;
            say("ERR climate\n");
        }
        return;
    }
    climate_failures = 0;
    climate = true;
    centi_celsius = (int16_t)(s.centi_celsius - OWN_HEAT_CENTI);
    /* The same water in cooler air is more relative humidity, 6 % of it for each kelvin. */
    uint32_t h = s.centi_percent + (uint32_t)s.centi_percent * OWN_HEAT_CENTI * 6 / 10000;
    centi_percent = (uint16_t)(h > 10000 ? 10000 : h);
}

static void report_climate(void) {
    say("T=");
    say_number((centi_celsius + (centi_celsius < 0 ? -5 : 5)) / 10);
    say(" H=");
    say_number((centi_percent + 50) / 100);
    say("\n");
}

static lamp_color color(uint32_t now) {
    if (dark)
        return LAMP_OFF;
    switch (co2) {
    case CO2_PREPARING:
        return LAMP_BLUE;
    case CO2_BROKEN:
        return now % 1000 < 500 ? LAMP_VIOLET : LAMP_OFF;
    case CO2_READY:
        break;
    }
    return air == AIR_BAD ? LAMP_RED : air == AIR_OPEN ? LAMP_YELLOW : LAMP_GREEN;
}

static void show_numbers(uint32_t now) {
    screen_content c = {
        .mode = co2 == CO2_READY    ? SCREEN_NUMBERS
                : co2 == CO2_BROKEN ? SCREEN_BROKEN
                                    : SCREEN_PREPARING,
        .air = air,
        .ppm = ppm,
        .climate = climate,
        .tenths_celsius = (int16_t)((centi_celsius + (centi_celsius < 0 ? -5 : 5)) / 10),
        .percent = (uint8_t)((centi_percent + 50) / 100),
        .minutes_dark = (uint8_t)(dark ? (DARK_MS - (now - dark_since) + 59999) / 60000 : 0),
        .brightness = lamp_level() <= 4 ? 1 : lamp_level() / 2 + 16,
    };
    screen_show(&c);
}

int main(void) {
    hal_watchdog_start(WATCHDOG_MS);
    hal_uart_init(BOARD_SERIAL, 115200);
    say(BOARD_NAME " " BOARD_VERSION "\n");
    lamp_start();
    button_init(&key, BOARD_KEY, HAL_IN_PULLUP);
    hal_every(BUTTON_HERTZ, look_at_button, 0);
    hal_i2c_init(BOARD_SENSORS, BOARD_SENSORS_HERTZ);
    hal_i2c_init(BOARD_SCREEN, BOARD_SCREEN_HERTZ);
    screen_start();

    uint32_t asked = 0, felt = 0, drawn = 0, told = 0;
    for (;;) {
        uint32_t now = hal_millis();
        hal_watchdog_feed();
        if (pressed) {
            pressed = false;
            dark = !dark;
            dark_since = now;
            say(dark ? "lamp off\n" : "lamp on\n");
        }
        if (dark && now - dark_since >= DARK_MS) {
            dark = false;
            say("lamp on\n");
        }
        lamp_run(color(now));
        if (now - asked >= ASK_MS) {
            asked = now;
            measure_co2(now);
        }
        if (now - felt >= CLIMATE_MS || !felt) {
            felt = now | 1;
            measure_climate();
            if (climate && now - told >= 4 * CLIMATE_MS) {
                told = now;
                report_climate();
            }
        }
        if (now - drawn >= SCREEN_MS) {
            drawn = now;
            show_numbers(now);
        }
        hal_idle();
    }
}
