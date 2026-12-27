#include "board.h"
#include "hal.h"
#include "hal_spi.h"
#include "hal_timer.h"

#include <stdbool.h>

/* Nearly all of the four striped banks */
static uint32_t large[62000];

static bool memory_is_good(void) {
    const uint32_t n = sizeof large / sizeof *large;
    for (uint32_t i = 0; i < n; i += 7)
        large[i] = i * 2654435761u;
    for (uint32_t i = 0; i < n; i += 7)
        if (large[i] != i * 2654435761u)
            return false;
    return true;
}

static void put_number(const char *before, uint32_t n) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do
        text[--at] = (char)('0' + n % 10);
    while (n /= 10);
    hal_uart_puts(BOARD_SERIAL, before);
    hal_uart_puts(BOARD_SERIAL, text + at);
}

/* The maker's SDK writes such jumps into RAM, with which it chains the handlers of an interrupt. Nothing like them
 * stands in this program: B over a halfword, LDR R0 with the word behind, BLX R0, POP {R0, PC}. */
static volatile uint32_t arrived;
static void target(void) {
    arrived++;
}
__attribute__((naked)) static void enter(uint32_t code) {
    __asm__("mov r1, r0\npush {r0, lr}\nbx r1");
}
static bool chain_is_good(void) {
    static struct {
        uint16_t code[6];
        void (*target)(void);
    } chain;
    /* Upside down: as they are they would be found in flash as data. `volatile`, or the compiler turns them itself. */
    static const volatile uint16_t other[] = {0x1fff, 0x2152, 0xb7fe, 0xb87f, 0x42fe, 0xffff};
    for (int i = 0; i < 6; i++)
        chain.code[i] = (uint16_t)~other[i];
    chain.target = target;
    __asm__ volatile("dsb\nisb" ::: "memory");
    enter((uint32_t)&chain | 1);
    return arrived == 1;
}

/* A thousand times a second */
static volatile uint32_t beats;
static void beat(void *context) {
    (void)context;
    beats++;
    if (beats % 5 == 0)
        hal_pin_write(BOARD_BLINK, !hal_pin_read(BOARD_BLINK));
}

/* A memory of its own on SPI: erased cells are 1, and what is written stays. More bytes than the FIFOs hold */
static bool flash_is_good(void) {
    enum { WRITE = 2, READ, STATUS = 5, ENABLE, HEAD = 4 };
    static const uint8_t enable = ENABLE, status[2] = {STATUS};
    static uint8_t out[HEAD + 28] = {WRITE, 0, 1, 0, 'r', 'o', 'u', 'n', 'd', ' ', 'i', 't', ' ', 'g', 'o', 'e', 's'};
    uint8_t in[sizeof out], busy[2];
    hal_pin_write(BOARD_BUS_CS, true);
    hal_pin_mode(BOARD_BUS_CS, HAL_OUT);
    if (hal_spi_init(BOARD_BUS, 20000000, 0) != HAL_OK)
        return false;
    hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, &enable, NULL, 1);
    hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, out, NULL, 17);
    do
        hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, status, busy, 2);
    while (busy[1] & 1);
    out[0] = READ;
    hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, out, in, sizeof in);
    for (uint32_t i = HEAD; i < sizeof in; i++)
        if (in[i] != (i < 17 ? out[i] : 0xff))
            return false;
    /* The status again, as one word of 16 bits */
    return hal_spi_exchange16(BOARD_BUS, BOARD_BUS_CS, STATUS << 8) % 256 == 0;
}

/* The other port hears itself, and the voltages are computed without floating-point hardware. */
static void reports(void) {
    float volts = (float)hal_adc_read(BOARD_LEVEL) * (3.3f / 65535);
    put_number("level ", (uint32_t)(volts * 1000 + 0.5f));
    volts = (float)hal_adc_read(BOARD_HALF) * (3.3f / 65535);
    put_number(" half ", (uint32_t)(volts * 1000 + 0.5f));
    static const char sent[] = "all that is sent comes back, also more than the FIFO holds";
    bool good = true;
    hal_uart_puts(BOARD_NEAR, sent);
    hal_sleep_ms(2);
    for (uint32_t i = 0; i < sizeof sent - 1; i++)
        good = good && hal_uart_get(BOARD_NEAR) == sent[i];
    hal_uart_puts(BOARD_SERIAL, good ? " mV near good" : " mV near bad");
    hal_uart_puts(BOARD_SERIAL, flash_is_good() ? " memory good" : " memory bad");
    /* The thermometer measures by itself; 1/16 degree in the upper twelve bits */
    static const uint8_t temperature = 0;
    uint8_t raw[2];
    if (hal_i2c_write_read(BOARD_COLD, BOARD_PROBE_ADDRESS, &temperature, 1, raw, 2) == HAL_OK) {
        uint32_t tenths = (uint32_t)(raw[0] << 8 | raw[1]) / 16 * 10 / 16;
        put_number(" ", tenths / 10);
        put_number(".", tenths % 10);
        hal_uart_puts(BOARD_SERIAL, " C");
    }
    hal_uart_puts(BOARD_SERIAL, "\r\n");
}

int main(void) {
    static const char *const reasons[] = {[HAL_RESET_POWER] = "power",
                                          [HAL_RESET_PIN] = "pin",
                                          [HAL_RESET_WATCHDOG] = "watchdog",
                                          [HAL_RESET_SOFTWARE] = "software"};
    hal_pin_mode(BOARD_BLINK, HAL_OUT);
    hal_pin_mode(BOARD_KEY, HAL_IN);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_init(BOARD_NEAR, 1000000);
    hal_i2c_init(BOARD_COLD, 400000);
    hal_uart_puts(BOARD_SERIAL, "ready after ");
    hal_uart_puts(BOARD_SERIAL, reasons[hal_reset_reason()]);
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    hal_uart_puts(BOARD_SERIAL, memory_is_good() ? "memory good\r\n" : "memory bad\r\n");
    hal_uart_puts(BOARD_SERIAL, chain_is_good() ? "chain good\r\n" : "chain bad\r\n");
    hal_pwm_set(BOARD_TONE, 1000, 250);
    hal_pulses(BOARD_LIGHTS, (const uint8_t[]){0x0a, 0x20, 0x03}, 3, 350, 650, 1300);
    if (hal_every(1000, beat, NULL) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "no beat\r\n");
    hal_watchdog_start(50);
    static char line[32];
    uint32_t length = 0;
    bool key = false;
    for (;;) {
        for (int got; (got = hal_uart_get(BOARD_SERIAL)) >= 0;) {
            if (got != '\r') {
                if (length < sizeof line - 1)
                    line[length++] = (char)got;
                continue;
            }
            line[length] = 0;
            length = 0;
            if (line[0] == '?')
                reports();
            if (line[0] == '!')
                for (;;) { /* until the watchdog bites */
                }
            hal_uart_puts(BOARD_SERIAL, "heard ");
            hal_uart_puts(BOARD_SERIAL, line);
            hal_uart_puts(BOARD_SERIAL, "\r\n");
        }
        if (hal_pin_read(BOARD_KEY) != key) {
            key = !key;
            hal_uart_puts(BOARD_SERIAL, key ? "key 1\r\n" : "key 0\r\n");
        }
        hal_watchdog_feed();
        hal_idle();
    }
}
