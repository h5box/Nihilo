/* The first program of a new chip: says hello, counts, blinks, sends back what it hears. */
#include "board.h"
#include "hal.h"
#include "hal_half.h"
#include "hal_sleep.h"
#include "hal_timer.h"
#include "sht40_drv.h"

static const hal_half bus = BOARD_WIRE;
static volatile bool touched;
/* On the timer of the tone, where the build would put a fifth output; there is no pin left for one. */
static const hal_pwm partner = {BOARD_PARTNER.pin, BOARD_TONE.timer, 4};

static void on_button(void) {
    touched = true;
}

static void number(uint32_t value) {
    char text[11];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    hal_uart_puts(BOARD_SERIAL, text + at);
}

/* Ten bits of a microsecond each for every byte, and 2 us for the wire to be free. */
HAL_IN_RAM static void ask(uint32_t count) {
    char text[] = "ping 0\n";
    text[5] = (char)('0' + count % 10);
    uint32_t from = hal_micros();
    hal_half_write(bus, text, sizeof text - 1);
    uint32_t took = hal_micros() - from;
    if (took < 70 || took > 75)
        hal_uart_puts(BOARD_SERIAL, "late\r\n");
}

static void listen(void) {
    static char heard[32];
    static size_t n;
    for (int c; (c = hal_half_get(bus)) >= 0;) {
        if (c != '\n' && n < sizeof heard - 1) {
            heard[n++] = (char)c;
            continue;
        }
        heard[n] = 0;
        n = 0;
        hal_uart_puts(BOARD_SERIAL, "heard ");
        hal_uart_puts(BOARD_SERIAL, heard);
        hal_uart_puts(BOARD_SERIAL, "\r\n");
    }
}

static volatile uint32_t beats;

static void beat(void *none) {
    (void)none;
    beats = beats + 1;
}

/* The button may end it. The watchers of pins work as ever, and so does the rest afterwards. A beat of 1 kHz rests with
 * everything else, and makes up for nothing. */
static void sleep(uint32_t ms) {
    hal_every(1000, beat, 0);
    hal_pin_wakes(BOARD_BUTTON, true);
    uint32_t slept = hal_sleep_deep(ms), before = beats;
    hal_pin_wakes(BOARD_BUTTON, false);
    hal_sleep_ms(10);
    if (before > 10 || beats - before < 9 || beats - before > 12)
        hal_uart_puts(BOARD_SERIAL, "the beat is wrong\r\n");
    hal_every(0, 0, 0);
    beats = 0;
    hal_uart_puts(BOARD_SERIAL, slept < ms ? "woken after " : slept < ms + 3 ? "slept well, " : "overslept, ");
    number(slept / 10);
    hal_uart_puts(BOARD_SERIAL, "0 ms\r\n");
}

int main(void) {
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_pin_mode(BOARD_BUTTON, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "hello, reset ");
    number(hal_reset_reason());
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    if (hal_half_init(bus, 1000000, BOARD_DIRECTION))
        hal_uart_puts(BOARD_SERIAL, "no bus\r\n");
    hal_pin_watch(BOARD_BUTTON, HAL_EDGE_FALLING, on_button);
    hal_pwm_set(BOARD_TONE, 4000, 300);
    hal_pwm_set(BOARD_SECOND, 50, 75);
    hal_pwm_set(BOARD_THIRD, 100000, 500);
    hal_pwm_set(partner, 10000, 100);
    hal_i2c_init(BOARD_CLIMATE, 400000);
    hal_watchdog_start(500);

    bool stuck = false, was_down = false;
    uint32_t raised = 0;
    for (uint32_t ticks = 0, next = hal_millis();; hal_idle()) {
        if (!stuck)
            hal_watchdog_feed();
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 100;
            ticks++;
            hal_pin_write(BOARD_LAMP, ticks & 1);
            hal_uart_puts(BOARD_SERIAL, "tick ");
            number(ticks);
            hal_uart_puts(BOARD_SERIAL, "\r\n");
            ask(ticks);
            if (raised && ticks == raised + 8) {
                hal_pwm_set(partner, 10000, 100);
                hal_pwm_set(BOARD_TONE, 10000, 300);
                raised = 0;
            }
            if (ticks == 3 || (raised && ticks == raised + 4)) {
                int mv = hal_adc_mv(BOARD_LEVEL);
                bool right = raised ? mv > 2200 && mv < 2420 : mv > 285 && mv < 375;
                number((uint32_t)mv);
                hal_uart_puts(BOARD_SERIAL, raised ? " mV is high" : " mV is low");
                hal_uart_puts(BOARD_SERIAL, right ? ", as it should be\r\n" : ", and wrong\r\n");
            }
            sht40_sample air;
            if (ticks == 2 && !sht40_read(BOARD_CLIMATE, BOARD_AIR_ADDRESS, &air)) {
                number((uint32_t)(air.centi_celsius + 50) / 100);
                hal_uart_puts(BOARD_SERIAL, " C\r\n");
            }
        }
        listen();
        if (touched)
            hal_uart_puts(BOARD_SERIAL, "touched\r\n");
        touched = false;
        bool down = !hal_pin_read(BOARD_BUTTON);
        if (down && !was_down)
            hal_uart_puts(BOARD_SERIAL, "pressed\r\n");
        was_down = down;
        for (int c; (c = hal_uart_get(BOARD_SERIAL)) >= 0;) {
            uint8_t byte = (uint8_t)c;
            stuck = stuck || byte == '!';
            if (byte == '<' || byte == '>') {
                sleep(byte == '<' ? 300 : 10000);
                next = hal_millis();
                continue;
            }
            if (byte == '+' && !raised) {
                hal_pwm_set(partner, 10000, 700);
                hal_pwm_set(BOARD_TONE, 10000, 1000);
                raised = ticks;
            }
            hal_uart_write(BOARD_SERIAL, &byte, 1);
        }
    }
}
