/* Sentinel firmware.
 *
 * Once a second: measure, show, report. Too hot: chirp until it cools down or
 * someone presses the button. Whatever other sentinels send in on the
 * serial link goes out again with its hop count raised, so a row of devices
 * reports through the last one.
 */
#include "board.h"
#include "hal.h"
#include "screen.h"
#include "sht40_drv.h"
#include "text.h"

#define PERIOD_MS 1000
#define ALARM_ON 4000 /* 40.00 C */
#define ALARM_OFF 3800
#define TONE_HZ 2700
/* A steady tone would heat the buzzer beyond its limit in a hot room, and the sensor with it. */
#define CHIRP_MS 200
#define PAUSE_MS 800
#define LOUD 500      /* permille of the time that the coil is on */
#define FAINT 250     /* half the heat, for a steady tone */
#define BEEP_MS 60000 /* at most, if nobody presses the button or says mute */
#define DEBOUNCE_MS 20
#define SUPPLY_LOW_MV 4400
#define WATCHDOG_MS 4000

typedef enum { QUIET, SOUNDING, MUTED } alarm_state;

static alarm_state alarm;
static uint32_t beep_end; /* 0: no beep */
static uint32_t chirp_next;
static bool chirping;
static int sensor_error; /* reported once, not every second */

/* Supply of the board in front of the regulator, through the divider. */
static uint32_t supply_mv(void) {
    uint32_t pin = (uint32_t)hal_adc_read(BOARD_VSENSE) * hal_supply_mv() >> 16;
    return pin * ((BOARD_RTOP_OHMS + BOARD_RBOT_OHMS) / 100) / (BOARD_RBOT_OHMS / 100);
}

static void tone(uint16_t permille) {
    hal_pwm_set(BOARD_TONE, permille ? TONE_HZ : 0, permille);
}

/* A chirp that begins late, because the display kept the loop busy, still has its full length. */
static void chirp(uint32_t now) {
    if (alarm != SOUNDING || (int32_t)(now - chirp_next) < 0)
        return;
    chirping = !chirping;
    tone(chirping ? LOUD : 0);
    chirp_next = now + (chirping ? CHIRP_MS : PAUSE_MS);
}

/* For whoever tests a device: the buzzer and the button without any heat. */
static void beep(bool on) {
    beep_end = on ? (hal_millis() + BEEP_MS) | 1 : 0;
    tone(on ? FAINT : 0);
}

static void set_alarm(alarm_state next) {
    if (next == alarm)
        return;
    alarm = next;
    beep_end = 0;
    chirping = false;
    chirp_next = hal_millis();
    tone(0);
    chirp(chirp_next);
    hal_uart_puts(BOARD_SERIAL, next == SOUNDING ? "ALARM\n" : next == MUTED ? "MUTED\n" : "OK\n");
}

static void report(const sht40_sample *s, uint32_t mv) {
    char line[40], *p = line;
    p = text_copy(p, "T=");
    p = text_fixed(p, s->centi_celsius, 1);
    p = text_copy(p, " H=");
    p = text_fixed(p, s->centi_percent, 1);
    p = text_copy(p, " V=");
    p = text_fixed(p, (int32_t)(mv / 10), 2);
    p = text_copy(p, mv < SUPPLY_LOW_MV ? " LOW\n" : "\n");
    hal_uart_puts(BOARD_SERIAL, line);
}

static void measure(void) {
    sht40_sample s;
    int e = sht40_read(BOARD_BUS, BOARD_ENV_ADDRESS, &s);
    if (e != HAL_OK) {
        if (e != sensor_error) {
            hal_uart_puts(BOARD_SERIAL, "ERR sensor\n");
            screen_error();
        }
        sensor_error = e;
        return;
    }
    sensor_error = 0;
    if (s.centi_celsius >= ALARM_ON && alarm == QUIET)
        set_alarm(SOUNDING);
    else if (s.centi_celsius < ALARM_OFF)
        set_alarm(QUIET);
    screen_show(s.centi_celsius, s.centi_percent, alarm != QUIET);
    report(&s, supply_mv());
}

/* A press counts once the contact has been closed for DEBOUNCE_MS. */
static bool button_pressed(uint32_t now) {
    static uint32_t since;
    static bool closed, reported;
    if (hal_pin_read(BOARD_BUTTON)) {
        closed = false;
        return false;
    }
    if (!closed) {
        closed = true;
        reported = false;
        since = now;
    }
    if (reported || now - since < DEBOUNCE_MS)
        return false;
    reported = true;
    return true;
}

/* A line from the device before us: "T=.." becomes "1 T=..", "1 .." becomes
 * "2 ..", and after nine hops it is dropped. */
static void relay(char *line) {
    char hop = '1';
    if (line[0] >= '1' && line[0] <= '9' && line[1] == ' ') {
        if (line[0] == '9')
            return;
        hop = line[0] + 1;
        line += 2;
    }
    char out[3] = {hop, ' ', 0};
    hal_uart_puts(BOARD_SERIAL, out);
    hal_uart_puts(BOARD_SERIAL, line);
    hal_uart_puts(BOARD_SERIAL, "\n");
}

static void receive(void) {
    static char line[48];
    static uint8_t length;
    int c;
    while ((c = hal_uart_get(BOARD_SERIAL)) >= 0) {
        if (c == '\r')
            continue;
        if (c != '\n') {
            if (length < sizeof line - 1)
                line[length++] = (char)c;
            continue;
        }
        line[length] = 0;
        length = 0;
        if (text_equal(line, "mute")) {
            if (alarm == SOUNDING)
                set_alarm(MUTED);
            else if (beep_end)
                beep(false);
        } else if (text_equal(line, "beep")) {
            if (alarm != SOUNDING)
                beep(true);
        } else if (text_equal(line, "version")) {
            hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\n");
        } else if (line[0]) {
            relay(line);
        }
    }
}

int main(void) {
    hal_pin_mode(BOARD_STATUS, HAL_OUT);
    hal_pin_mode(BOARD_BUTTON, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\n");
    hal_watchdog_start(WATCHDOG_MS);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    screen_start();

    uint32_t next = hal_millis();
    for (;;) {
        uint32_t now = hal_millis();
        hal_watchdog_feed();
        receive();
        bool pressed = button_pressed(now);
        if (beep_end && (pressed || (int32_t)(now - beep_end) >= 0))
            beep(false);
        if (pressed && alarm == SOUNDING)
            set_alarm(MUTED);
        chirp(hal_millis());
        if ((int32_t)(now - next) >= 0) {
            next += PERIOD_MS;
            hal_pin_write(BOARD_STATUS, true);
            measure();
            hal_pin_write(BOARD_STATUS, false);
        }
        hal_idle();
    }
}
