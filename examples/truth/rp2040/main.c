/* An RP2040 that measures itself from its RAM, twice, and then is a USB drive with the file RESULT.TXT of lines `name
 * value`.
 *
 * It writes no flash, leaves the core voltage alone, stays at 125 MHz, drives no pin but that of the light, and tells
 * nothing by which one board could be told from another. */
#include "drive.h"
#include "truth.h"

/* --------------------------------------------------------------- the result */

static char text[49152];
static uint32_t length;
static bool failed;

static void put(const char *s) {
    for (; *s && length < sizeof text; s++)
        text[length++] = *s;
}

static void put_number(uint32_t value) {
    char digits[11];
    int at = sizeof digits - 1;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    put(digits + at);
}

void say2(const char *group, const char *name, uint32_t value) {
    put(group);
    put(name);
    put(" ");
    put_number(value);
    put("\r\n");
}

void say(const char *name, uint32_t value) {
    say2("", name, value);
}

void say_range(const char *name, const uint32_t *values, uint32_t n) {
    uint32_t least = values[0], most = values[0];
    for (uint32_t i = 1; i < n; i++) {
        least = values[i] < least ? values[i] : least;
        most = values[i] > most ? values[i] : most;
    }
    say2(name, "_least", least);
    say2(name, "_most", most);
}

void stuck(const char *what) {
    failed = true;
    put("# never came: ");
    put(what);
    put("\r\n");
}

/* ---------------------------------------------------------------- the light */

/* A WS2812. Boards differ in which of red and green comes first, so no colour here means something by that. */
static void light(uint32_t colours) {
    uint32_t old = io_irq_off();
    for (uint32_t bit = BIT(23); bit; bit >>= 1) {
        /* 0.76 or 0.3 us high, then low for 0.8, less the 12 to 20 cycles that the loops see late */
        uint32_t high = colours & bit ? 80 : 28, began = now();
        REG(SIO_GPIO_OUT_SET) = BIT(BOARD_LIGHT);
        while (between(began, now()) < high) {
        }
        REG(SIO_GPIO_OUT_CLR) = BIT(BOARD_LIGHT);
        began = now();
        while (between(began, now()) < 114) {
        }
    }
    io_irq_restore(old);
}
enum { DARK = 0, WORKING = 0x000018, READY = 0x101010, WRONG = 0x181800 };

/* Steady when all is well, blinking when not */
static void shine(void) {
    static uint32_t last, on;
    if (!failed) {
        if (!on)
            light(READY);
        on = 1;
    } else if (hal_millis() - last > 250) {
        last = hal_millis();
        on = !on;
        light(on ? WRONG : DARK);
    }
}

static _Noreturn void show(void) {
    if (failed)
        put("# something went wrong, so the light blinks; what stands above is still worth having\r\n");
    drive_show(text, length, shine);
}

/* What was measured until then is still shown. The unit of USB needs no interrupt. */
void HardFault_Handler(void);
void HardFault_Handler(void) {
    failed = true;
    put("\r\n# the core has faulted\r\n");
    show();
}

int main(void) {
    static void (*const asks[])(void) = {ask_core, ask_clocks, ask_converter, ask_uart,     ask_spi,   ask_i2c,
                                         ask_pwm,  ask_pio,    ask_dma,       ask_watchdog, ask_flash, ask_exactly};
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
    hal_pin_write(BOARD_LIGHT, false);
    hal_delay_us(400);
    light(WORKING);
    put("# An RP2040 has measured itself, twice, in cycles of 8 ns; send this file back as it is. ");
    put("https://github.com/h5box/nihilo, examples/truth/rp2040\r\n");
    /* SYSINFO, and what core.c reads and writes */
    CLEAR(RESETS_RESET) = BIT(19);
    UNTIL("reset", REG(RESETS_DONE) & BIT(19))
    say("chip_revision", REG(0x40000000) >> 28);
    say("rom_version", *(const volatile uint8_t *)0x13);
    for (uint32_t round = 0; round < 2; round++) {
        put(round ? "# the second time\r\n" : "# the first time\r\n");
        for (uint32_t i = 0; i < COUNT(asks); i++)
            asks[i]();
    }
    show();
}
