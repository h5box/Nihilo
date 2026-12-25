/* hal_spi.h against parts of all four modes, which answer each word with the one before it. */
#include "board.h"
#include "hal.h"
#include "hal_spi.h"
#include "hal_timer.h"

static void tell(const char *what, bool right) {
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, right ? " right\r\n" : " wrong\r\n");
}

/* Bytes that come back one place later, behind `first`; the part has words of `size` bytes. */
static bool echoed(const uint8_t *out, const uint8_t *in, size_t n, size_t size) {
    for (size_t i = 0; i < n; i++)
        if (in[i] != (i < size ? 0xa5 : out[i - size]))
            return false;
    return true;
}

/* In RAM, for it measures how long the driver takes. */
HAL_IN_RAM int main(void) {
    static const hal_pin selects[] = {BOARD_CSA, BOARD_CSB, BOARD_CSC, BOARD_CSD};
    static const hal_spi b = {BOARD_BUS.sck, BOARD_BUS.mosi, BOARD_ANSWERB};
    static const hal_spi c = {BOARD_BUS.sck, BOARD_BUS.mosi, BOARD_ANSWERC};
    static const hal_spi d = {BOARD_BUS.sck, BOARD_BUS.mosi, BOARD_ANSWERD};
    static uint8_t out[200], in[200];
    hal_uart_init(BOARD_SERIAL, 115200);
    for (int i = 0; i < 4; i++) {
        hal_pin_write(selects[i], true);
        hal_pin_mode(selects[i], HAL_OUT);
    }
    for (size_t i = 0; i < sizeof out; i++)
        out[i] = (uint8_t)(i * 37 + 1);

    tell("range", hal_spi_init(BOARD_BUS, 78125, 0) == HAL_ERANGE && hal_spi_init(BOARD_BUS, 1000000, 4) == HAL_ERANGE);

    /* 72 bits of 100 ns, a gap of half a bit on both sides, and what the core does besides */
    bool good = !hal_spi_init(BOARD_BUS, 10999999, 0);
    uint32_t from = hal_cycles();
    hal_spi_exchange(BOARD_BUS, BOARD_CSA, out, in, 9);
    uint32_t took = hal_cycles() - from;
    tell("mode 0", good && echoed(out, in, 9, 1));
    tell("length", took >= 73 * 8 && took < 73 * 8 + 400);

    hal_spi_gap(b, 5000);
    good = !hal_spi_init(b, 1000000, 1);
    from = hal_cycles();
    good = good && hal_spi_exchange16(b, BOARD_CSB, 0x1234) == 0xa5a5;
    took = hal_cycles() - from;
    tell("mode 1", good);
    /* The unit itself is ready 1.8 us after the last bit, as measured on a real chip. */
    tell("gap", took >= 26 * 80 && took < 26 * 80 + 144 + 300);

    good = !hal_spi_init(c, 3000000, 2);
    hal_spi_exchange(c, BOARD_CSC, out, in, sizeof out);
    tell("mode 2", good && echoed(out, in, sizeof out, 1));

    good = !hal_spi_init(d, 78126, 3);
    hal_spi_exchange(d, BOARD_CSD, out, in, 12);
    tell("mode 3", good && echoed(out, in, 12, 4));

    /* In pieces, and one way only */
    hal_spi_init(BOARD_BUS, 1000000, 0);
    hal_pin_write(BOARD_CSA, false);
    hal_spi_exchange(BOARD_BUS, HAL_NO_PIN, out, NULL, 2);
    hal_spi_exchange(BOARD_BUS, HAL_NO_PIN, NULL, in, 3);
    hal_pin_write(BOARD_CSA, true);
    tell("pieces", in[0] == out[1] && !in[1] && !in[2]);

    /* One pin that sends and hears leads back to its own unit, as a real chip showed. */
    static const hal_spi turned = {BOARD_BUS.sck, BOARD_BUS.mosi, BOARD_BUS.mosi};
    good = !hal_spi_init(turned, 1000000, 0);
    hal_spi_exchange(turned, HAL_NO_PIN, out, in, 65);
    for (int i = 0; i < 65; i++)
        good = good && in[i] == out[i];
    tell("back", good);
    hal_uart_puts(BOARD_SERIAL, "done\r\n");
    for (;;)
        hal_idle();
}
