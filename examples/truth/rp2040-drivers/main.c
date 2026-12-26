/* An RP2040 that tries the drivers of its package from its RAM. No wire is needed: a serial port and SPI hear
 * themselves inside the chip, sampler.c looks at the one pin that anything here drives, that of the light, and the
 * computer is the other end of USB: a serial port that says the result, a line `name value` for each, and again every
 * two seconds. Half a minute later the chip is the drive RPI-RP2 again.
 *
 * Left out is what needs another pin (I2C) or the flash (hal_store.h). */
#include "board.h"
#include "hal.h"
#include "hal_half.h"
#include "hal_spi.h"
#include "hal_timer.h"
#include "hal_usb.h"
#include "try.h"

static const hal_uart LINE = {BOARD_LIGHT, HAL_GPIO17, HAL_UART0};
static const hal_pwm PULSE = {BOARD_LIGHT};
static uint8_t out[512], in[512];

/* ------------------------------------------------------------- the result */

static char text[8192];
static uint32_t length;

static void put(const char *s) {
    for (; *s && length < sizeof text; s++)
        text[length++] = *s;
}
void say2(const char *group, const char *name, uint32_t value) {
    char digits[11];
    int at = sizeof digits - 1;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    put(group);
    put(name);
    put(" ");
    put(digits + at);
    put("\r\n");
}
void say(const char *name, uint32_t value) {
    say2("", name, value);
}

static uint32_t microseconds_of(uint32_t cycles) {
    return cycles / PER_US;
}

/* ------------------------------------------------------------- time */

static volatile uint32_t beats, last_beat, beat_least, beat_most;
static void beat(void *context) {
    (void)context;
    uint32_t t = hal_cycles(), took = t - last_beat;
    if (beats++) {
        beat_least = took < beat_least ? took : beat_least;
        beat_most = took > beat_most ? took : beat_most;
    }
    last_beat = t;
}
static void beats_at(const char *name, uint32_t hertz) {
    beats = beat_most = 0;
    beat_least = ~0u;
    say2(name, "_error", (uint32_t)-hal_every(hertz, beat, 0));
    hal_delay_us(100000);
    hal_every(0, 0, 0);
    say2(name, "_in_100_ms", beats);
    say2(name, "_least", beat_least);
    say2(name, "_most", beat_most);
}

static void time(void) {
    say("reset_reason", hal_reset_reason());
    uint32_t began = hal_cycles();
    say("cycles_of_hal_cycles", hal_cycles() - began);
    static const uint32_t waits[] = {1, 10, 1000};
    static const char *const names[] = {"1", "10", "1000"};
    for (uint32_t i = 0; i < COUNT(waits); i++) {
        began = hal_cycles();
        hal_delay_us(waits[i]);
        say2("delay_us_", names[i], hal_cycles() - began);
    }
    for (uint32_t i = 0; i < 2; i++) {
        began = hal_micros();
        hal_sleep_ms(waits[i]);
        say2("sleep_us_for_ms_", names[i], hal_micros() - began);
    }
    began = hal_micros();
    hal_idle();
    say("idle_us", hal_micros() - began);
    beats_at("beat_1000", 1000);
    beats_at("beat_20000", 20000);
    beats_at("beat_33333", 33333);
}

/* ------------------------------------------------------------- pins */

/* Every pin that nothing hangs at, as an input: what its two resistors make of it. A bit for each. */
static void pulls(void) {
    uint32_t up = 0, down = 0;
    for (hal_pin pin = 0; pin < 30; pin++) {
        if (pin == BOARD_LIGHT)
            continue;
        hal_pin_mode(pin, HAL_IN_PULLUP);
        hal_delay_us(20);
        up |= (uint32_t)hal_pin_read(pin) << pin;
        hal_pin_mode(pin, HAL_IN_PULLDOWN);
        hal_delay_us(20);
        down |= (uint32_t)hal_pin_read(pin) << pin;
    }
    say("pins_high_when_pulled_up", up);
    say("pins_high_when_pulled_down", down);
}

static void at_the_pin(void) {
    hal_pwm_set(PULSE, 0, 0);
    uint32_t began = hal_cycles();
    hal_pwm_set(PULSE, 100000, 250);
    say("pwm_set_us", microseconds_of(hal_cycles() - began));
    sampler_starts(1);
    sampler_says("pwm_100000_250", ~0u);
    hal_pwm_set(PULSE, 1000, 700);
    hal_delay_us(2000);
    sampler_starts(100);
    sampler_says("pwm_1000_700", ~0u);
    hal_pwm_set(PULSE, 100000, 0);
    hal_delay_us(2000);
    for (uint32_t i = 0; i < 48; i++)
        out[i] = (uint8_t)(i * 37);
    sampler_starts(1);
    began = hal_micros();
    int error = hal_pulses(PULSE, out, 48, 300, 800, 1400);
    say("pulses_us", hal_micros() - began);
    say("pulses_error", (uint32_t)-error);
    sampler_says("pulses_300_800_1400", ~0u);
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
    hal_pin_write(BOARD_LIGHT, false);
}

/* ------------------------------------------------------------- serial */

enum { UART_CR = 0x30, UART_LBE = 1 << 7 };

/* The pin has nothing of it: the port hears itself. */
static void loops(void) {
    REG(IO_CTRL(LINE.tx)) = 31;
    SET(UART0 + UART_CR) = UART_LBE;
}
static void heard(const char *name, uint32_t n, uint32_t micros) {
    uint32_t got = 0, right = 0, began = hal_micros();
    while (got < n && hal_micros() - began < 20000) {
        int byte = hal_uart_get(LINE);
        if (byte < 0)
            continue;
        right += byte == out[got % sizeof out];
        got++;
    }
    say2(name, "_got", got);
    say2(name, "_right", right);
    say2(name, "_damaged", hal_uart_damaged(LINE));
    say2(name, "_us", micros);
}
static void serial(void) {
    static const struct {
        const char *name;
        uint32_t baud;
        char parity;
        int stops;
    } ways[] = {{"uart_115200", 115200, 'N', 1}, {"uart_115200_e2", 115200, 'E', 2}, {"uart_1m", 1000000, 'N', 1},
                {"uart_1m_o1", 1000000, 'O', 1}, {"uart_3m", 3000000, 'N', 1},       {"uart_7800k", 7800000, 'N', 1}};
    for (uint32_t i = 0; i < sizeof out; i++)
        out[i] = (uint8_t)(i * 73 + (i >> 8));
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        hal_uart_init(LINE, ways[i].baud);
        hal_uart_format(LINE, ways[i].parity, ways[i].stops);
        loops();
        uint32_t began = hal_micros();
        hal_uart_write(LINE, out, 203); /* not a multiple of four: the last are only told by the timeout */
        while (REG(UART_FR(UART0)) & UART_BUSY) {
        }
        heard(ways[i].name, 203, hal_micros() - began);
    }
    /* More than there is room for */
    hal_uart_init(LINE, 1000000);
    loops();
    hal_uart_write(LINE, out, 300);
    hal_sleep_ms(1);
    heard("uart_300_unread", 300, 0);
}

/* The first port of PIO1 speaks at the pin of the light, and the second, whose sending machine rests, hears it there.
 */
static void half(void) {
    static const hal_half SPEAKS = {BOARD_LIGHT, BOARD_LIGHT, HAL_PIO1_A},
                          HEARS = {BOARD_LIGHT, BOARD_LIGHT, HAL_PIO1_B};
    static const struct {
        const char *name;
        uint32_t baud, sampled;
    } ways[] = {{"half_115200", 115200, 10}, {"half_1m", 1000000, 2}, {"half_3m", 3000000, 1}};
    enum { BYTES = 32 };
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        hal_half_init(SPEAKS, ways[i].baud, HAL_NO_PIN);
        hal_half_init(HEARS, ways[i].baud, HAL_NO_PIN);
        CLEAR(0x50300000) = BIT(2);
        hal_delay_us(200);
        while (hal_half_get(HEARS) >= 0) {
        }
        uint32_t damaged = hal_half_damaged(HEARS), right = 0, got = 0;
        sampler_starts(ways[i].sampled);
        uint32_t began = hal_micros();
        hal_half_write(SPEAKS, out, BYTES);
        say2(ways[i].name, "_us", hal_micros() - began);
        sampler_says(ways[i].name, ~0u);
        for (int byte; (byte = hal_half_get(HEARS)) >= 0; got++)
            right += byte == out[got % BYTES];
        say2(ways[i].name, "_got", got);
        say2(ways[i].name, "_right", right);
        say2(ways[i].name, "_damaged", hal_half_damaged(HEARS) - damaged);
        say2(ways[i].name, "_hears_itself", hal_half_get(SPEAKS) >= 0);
    }
    SET(RESETS_RESET) = BIT(RESET_PIO1);
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
}

/* ---------------------------------------------------------------- SPI */

static void spi(void) {
    /* All at the pin of the light, whose function here is the input of the unit: so none is driven. */
    static const hal_spi BUS = {BOARD_LIGHT, BOARD_LIGHT, BOARD_LIGHT, HAL_SPI0};
    static const struct {
        const char *name;
        uint32_t hertz;
        int mode;
    } ways[] = {{"spi_1m_0", 1000000, 0},   {"spi_1m_1", 1000000, 1},   {"spi_1m_2", 1000000, 2},
                {"spi_1m_3", 1000000, 3},   {"spi_10m_0", 10000000, 0}, {"spi_10m_3", 10000000, 3},
                {"spi_63m_0", 62500000, 0}, {"spi_63m_3", 62500000, 3}};
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        say2(ways[i].name, "_error", (uint32_t)-hal_spi_init(BUS, ways[i].hertz, ways[i].mode));
        CLEAR(SPI0 + 4) = BIT(1);
        SET(SPI0 + 4) = BIT(0); /* hears itself */
        SET(SPI0 + 4) = BIT(1);
        uint32_t began = hal_cycles(), wrong = 0;
        hal_spi_exchange(BUS, HAL_NO_PIN, out, in, 256);
        say2(ways[i].name, "_256_bytes", hal_cycles() - began);
        for (uint32_t k = 0; k < 256; k++)
            wrong += in[k] != out[k];
        say2(ways[i].name, "_wrong", wrong);
        began = hal_cycles();
        uint32_t word = hal_spi_exchange16(BUS, HAL_NO_PIN, 0xa35c);
        say2(ways[i].name, "_word", hal_cycles() - began);
        say2(ways[i].name, "_word_right", word == 0xa35c);
    }
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
}

/* ---------------------------------------------------------- converter */

/* Nothing hangs at the pins, so only the time says something. */
static void converter(void) {
    static const hal_adc PIN = {HAL_GPIO26};
    hal_adc_read(PIN);
    uint32_t began = hal_cycles();
    for (uint32_t i = 0; i < 16; i++)
        hal_adc_read(PIN);
    say("adc_16_readings", hal_cycles() - began);
}

/* ---------------------------------------------------------------- USB */

/* What the computer says until it has been silent for half a second it gets back; ten seconds are its time for that. It
 * works without that. */
static void echo(void) {
    enum { WAIT_MS = 10000, LONG_MS = 500 };
    uint32_t began = hal_millis(), last = began, got = 0, sum = 0;
    while (hal_millis() - began < WAIT_MS && !(got && hal_millis() - last > LONG_MS)) {
        for (int byte; (byte = hal_usb_get(BOARD_HOST)) >= 0;) {
            uint8_t back = (uint8_t)byte;
            got++;
            sum += back;
            last = hal_millis();
            hal_usb_write(BOARD_HOST, &back, 1);
        }
        hal_idle();
    }
    say("cdc_got", got);
    say("cdc_sum", sum);
}
/* As fast as the computer fetches */
static void many(void) {
    enum { PIECES = 64 };
    for (uint32_t i = 0; i < sizeof out; i++)
        out[i] = i % 64 < 62 ? '.' : i % 64 == 62 ? '\r' : '\n';
    uint32_t began = hal_micros(), failed = 0;
    for (uint32_t i = 0; i < PIECES; i++)
        failed += hal_usb_write(BOARD_HOST, out, sizeof out) != HAL_OK;
    say("cdc_32768_bytes_us", hal_micros() - began);
    say("cdc_pieces_lost", failed);
}

int main(void) {
    static void (*const tries[])(void) = {time, pulls, at_the_pin, serial, half, spi, converter};
    enum { SHOWN_MS = 30000, EACH_MS = 2000, PLUG_MS = 5000 };
    hal_init();
    hal_pin_write(BOARD_LIGHT, false);
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
    put("# An RP2040 has tried its drivers: https://github.com/h5box/nihilo, examples/truth/rp2040-drivers\r\n");
    say("chip_revision", REG(SYSINFO_CHIP_ID) >> 28);
    for (uint32_t i = 0; i < COUNT(tries); i++)
        tries[i]();
    hal_usb_init(BOARD_HOST);
    uint32_t began = hal_millis();
    while (!hal_usb_connected(BOARD_HOST) && hal_millis() - began < PLUG_MS)
        hal_idle();
    say("cdc_connected_after_ms", hal_millis() - began);
    echo();
    many();
    say("cdc_given_up", hal_usb_given_up(BOARD_HOST));
    say("tries_done", 1);
    for (began = hal_millis(); hal_millis() - began < SHOWN_MS; hal_sleep_ms(EACH_MS))
        hal_usb_write(BOARD_HOST, text, length);
    io_rom_call(io_rom_find("UB"), 0, 0, 0, 0);
    for (;;)
        hal_idle();
}
