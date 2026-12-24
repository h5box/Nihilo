/* hal_can.h with two nodes that behave and one of another rate. */
#include "board.h"
#include "hal.h"
#include "hal_can.h"

static void tell(const char *what, bool right) {
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, right ? " right\r\n" : " wrong\r\n");
}

/* The next frame within 100 ms */
static bool next(hal_can_frame *f) {
    for (uint32_t from = hal_millis(); hal_millis() - from < 200;)
        if (hal_can_get(BOARD_BUS, f))
            return true;
    return false;
}

static bool is(const hal_can_frame *f, char data) {
    return f->id == 0x205 && !f->extended && !f->remote && f->length == 2 && f->data[0] == data && f->data[1] == data;
}

static void filter(uint32_t code, uint32_t any) {
    volatile uint32_t *mode = (volatile uint32_t *)0x6002b000, *bytes = (volatile uint32_t *)0x6002b040;
    *mode = 9;
    for (int i = 0; i < 4; i++) {
        bytes[i] = code >> (24 - 8 * i) & 0xff;
        bytes[4 + i] = any >> (24 - 8 * i) & 0xff;
    }
    *mode = 8;
}

int main(void) {
    static const hal_can_frame wrong[] = {
        {.id = 0x800}, {.id = 1u << 29, .extended = true}, {.length = 9}, {.fd = true}, {.fast = true},
    };
    hal_can_frame f;
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pin_write(BOARD_KEEPAWAY, true);
    hal_pin_mode(BOARD_KEEPAWAY, HAL_OUT);

    bool good = hal_can_init(BOARD_BUS, 0, 0) == HAL_ERANGE && hal_can_init(BOARD_BUS, 2000000, 0) == HAL_ERANGE &&
                hal_can_init(BOARD_BUS, 100, 0) == HAL_ERANGE &&
                hal_can_init(BOARD_BUS, 1000000, 2000000) == HAL_ERANGE;
    static const uint32_t rates[] = {196, 10000, 83333, 125000, 250000, 500000, 800000, 1000000};
    for (size_t i = 0; i < sizeof rates / sizeof *rates; i++)
        good = good && !hal_can_init(BOARD_BUS, rates[i], 0);
    for (size_t i = 0; i < sizeof wrong / sizeof *wrong; i++)
        good = good && hal_can_send(BOARD_BUS, &wrong[i]) == HAL_ERANGE;
    tell("range", good);

    /* One is being sent and eight wait. The longest goes first, or it would be gone before the last is there; for
     * the same reason they lie in RAM. */
    static hal_can_frame frames[] = {
        {.id = 0x1abcdef, .extended = true, .length = 8, .data = "Extended"},
        {.id = 0x123, .length = 5, .data = "hello"},
        {.id = 1, .remote = true, .length = 8},
        {.id = 0x10, .length = 1, .data = {0}},
        {.id = 0x11, .length = 1, .data = {1}},
        {.id = 0x12, .length = 1, .data = {2}},
        {.id = 0x13, .length = 1, .data = {3}},
        {.id = 0x14, .length = 1, .data = {4}},
        {.id = 0x15, .length = 1, .data = {5}},
    };
    good = true;
    for (size_t i = 0; i < sizeof frames / sizeof *frames; i++)
        good = good && !hal_can_send(BOARD_BUS, &frames[i]);
    tell("queue", hal_can_send(BOARD_BUS, &frames[0]) == HAL_EFULL && good);

    good = !hal_can_accept(BOARD_BUS, 0x1300000, 0x1ff00000, true) && !hal_can_accept(BOARD_BUS, 0x20f, 0x7f0, false);
    good = good && next(&f) && is(&f, 'a') && next(&f) && is(&f, 'b');
    hal_sleep_ms(5);
    tell("filter", good && !hal_can_get(BOARD_BUS, &f));

    good = !hal_can_accept(BOARD_BUS, 0x1234567, 0x1fffffff, true) && next(&f);
    good = good && f.id == 0x1234567 && f.extended && !f.remote && f.length == 1 && f.data[0] == 'y';
    tell("extended", good);

    /* 36 frames for the 32 places of the driver */
    hal_sleep_ms(70);
    good = hal_can_status(BOARD_BUS).lost == 4;
    for (char k = 0; k < HAL_CAN_BUFFER; k++)
        good = good && hal_can_get(BOARD_BUS, &f) && is(&f, (char)(k < 10 ? '0' + k : 'a' + k - 10));
    tell("buffer", good && !hal_can_get(BOARD_BUS, &f));

    /* 14 frames of 5 bytes for the 64 of the controller, while no interrupt can fetch them */
    good = true;
    __asm__ volatile("csrci mstatus, 8");
    while (hal_millis() < 300) {
    }
    __asm__ volatile("csrsi mstatus, 8");
    for (char k = 0; k < 12; k++)
        good = good && next(&f) && is(&f, (char)(k < 10 ? '0' + k : 'a' + k - 10));
    tell("overrun", good && !hal_can_get(BOARD_BUS, &f) && hal_can_status(BOARD_BUS).lost == 6);

    /* 32 broken frames of 8 errors each */
    hal_can_health h = hal_can_status(BOARD_BUS);
    good = h.state == HAL_CAN_ACTIVE && !h.send_errors;
    hal_pin_write(BOARD_KEEPAWAY, false);
    hal_delay_us(10);
    bool passive = false;
    for (int i = 0; i < 3; i++)
        good = good && !hal_can_send(BOARD_BUS, &(hal_can_frame){.id = 0x7f, .length = 1, .data = {0xff}});
    for (uint32_t from = hal_micros(); h.state != HAL_CAN_OFF && hal_micros() - from < 10000;) {
        h = hal_can_status(BOARD_BUS);
        passive |= h.state == HAL_CAN_PASSIVE;
    }
    uint32_t off = hal_micros();
    good = good && passive && h.state == HAL_CAN_OFF && hal_can_send(BOARD_BUS, &f) == HAL_EBUS;
    tell("off", good);
    hal_pin_write(BOARD_KEEPAWAY, true);
    while (h.state == HAL_CAN_OFF && hal_micros() - off < 10000)
        h = hal_can_status(BOARD_BUS);
    off = hal_micros() - off;
    good = off >= 1395 && off < 1430 && h.state == HAL_CAN_ACTIVE && !h.send_errors && !h.receive_errors;
    good = good && !hal_can_send(BOARD_BUS, &(hal_can_frame){.id = 0x77, .length = 1, .data = "b"});
    tell("back", good && next(&f) && is(&f, 'z'));

    /* The filter of the controller itself, TRM figure 31.4-2, for what the driver would take */
    filter(0x1234566u << 3, 0);
    hal_sleep_ms(75);
    good = !hal_can_get(BOARD_BUS, &f);
    filter(0x1234567u << 3, 0);
    good = good && next(&f) && f.id == 0x1234567 && f.extended;
    hal_sleep_ms(50);
    good = good && !hal_can_get(BOARD_BUS, &f);
    filter(0x205u << 21 | 'q' << 8, 0xff);
    good = good && next(&f) && is(&f, 'q');
    hal_sleep_ms(50);
    tell("filter of the chip", good && !hal_can_get(BOARD_BUS, &f));
    hal_uart_puts(BOARD_SERIAL, "done\r\n");
    for (;;)
        hal_idle();
}
