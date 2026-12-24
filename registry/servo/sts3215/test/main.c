/* Finds the servos, sends both to 90 degrees and tells on the bus itself what they answer. */
#include "board.h"
#include "hal.h"
#include "sts_servo.h"

static void number(uint32_t value) {
    char text[12];
    int at = sizeof text;
    text[--at] = 0;
    do
        text[--at] = (char)('0' + value % 10);
    while (value /= 10);
    hal_uart_puts(BOARD_BUS, text + at);
}

static void tell(const char *before, uint32_t value, const char *after) {
    hal_uart_puts(BOARD_BUS, before);
    number(value);
    hal_uart_puts(BOARD_BUS, after);
}

static servo_reader reader;

/* Sends the question and waits for the answer of `id`. What it sends it hears as well. */
static bool ask(uint8_t id, const uint8_t *packet, size_t n) {
    while (hal_uart_get(BOARD_BUS) >= 0)
        ;
    reader = (servo_reader){0};
    hal_uart_write(BOARD_BUS, packet, n);
    size_t own = n;
    for (uint32_t begun = hal_micros(); hal_micros() - begun < 3000;) {
        int byte = hal_uart_get(BOARD_BUS);
        if (byte < 0)
            continue;
        if (own)
            own--;
        else if (servo_feed(&reader, (uint8_t)byte) && servo_id(reader.bytes) == id)
            return true;
    }
    return false;
}

static uint32_t position(uint8_t id) {
    uint8_t packet[8];
    return ask(id, packet, servo_read(packet, id, SERVO_REG_POSITION, 2)) ? servo_word(servo_data(reader.bytes)) : 9999;
}

int main(void) {
    enum { GOAL = 2048 + 1024 };
    static const uint8_t ids[] = {1, 2}, goals[] = {GOAL & 255, GOAL >> 8, GOAL & 255, GOAL >> 8};
    uint8_t packet[24], arrived = 0, said[2] = {0};
    hal_init();
    hal_uart_init(BOARD_BUS, 1000000);
    hal_sleep_ms(20);
    for (int i = 0; i < 2; i++) {
        if (!ask(ids[i], packet, servo_ping(packet, ids[i]))) {
            tell("NO ", ids[i], "\n");
            continue;
        }
        uint32_t at = position(ids[i]);
        tell("FOUND ", ids[i], " at ");
        number(at);
        hal_uart_puts(BOARD_BUS, "\n");
    }
    hal_uart_write(BOARD_BUS, packet, servo_sync_write(packet, ids, 2, SERVO_REG_GOAL, goals, 2));
    for (;;) {
        hal_sleep_ms(20);
        for (int i = 0; i < 2; i++) {
            uint32_t at = position(ids[i]);
            if (at == 9999)
                continue;
            uint8_t faults = servo_code(reader.bytes);
            if (faults != said[i]) {
                tell("", ids[i], " says ");
                number(faults);
                hal_uart_puts(BOARD_BUS, "\n");
                said[i] = faults;
            }
            if (!(arrived >> i & 1) && at + 12 > GOAL && at < GOAL + 12) {
                tell("", ids[i], " is there\n");
                arrived = (uint8_t)(arrived | 1 << i);
            }
        }
    }
}
