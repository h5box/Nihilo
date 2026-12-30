#include "link.h"

#include "board.h"
#include "hal.h"

enum { SAY_MS = 50, LONGEST = 48 };

link_state drive;
static bool open;
static uint32_t said_at;
static char line[LONGEST];
static uint8_t length;

void link_close(void) {
    open = false;
    hal_pin_write(BOARD_LINK.tx, false);
    hal_pin_mode(BOARD_LINK.tx, HAL_OUT);
}

void link_open(void) {
    drive = (link_state){0};
    length = 0;
    open = true;
    hal_uart_init(BOARD_LINK, 115200);
    said_at = hal_millis() - SAY_MS;
}

static void say(uint16_t rpm) {
    char text[8] = "v ";
    uint8_t n = 2, digits = 1;
    for (uint16_t left = rpm; left >= 10; left /= 10)
        digits++;
    for (uint8_t i = digits; i-- > 0; rpm /= 10)
        text[n + i] = (char)('0' + rpm % 10);
    n = (uint8_t)(n + digits);
    text[n++] = '\n';
    hal_uart_write(BOARD_LINK, text, n);
}

/* The number behind `name` and a blank, times ten for each of `places` behind the point; -1 if the line has none. */
static int32_t number(char name, uint8_t places) {
    for (uint8_t i = 0; i + 2 < length; i++) {
        if (line[i] != name || line[i + 1] != ' ' || (i && line[i - 1] != ' '))
            continue;
        int32_t value = -1;
        uint8_t k = (uint8_t)(i + 2);
        for (; k < length && line[k] >= '0' && line[k] <= '9' && value < 100000; k++)
            value = (value < 0 ? 0 : value * 10) + (line[k] - '0');
        if (value < 0)
            return value;
        bool more = k < length && line[k] == '.';
        for (; places; places--) {
            more = more && ++k < length && line[k] >= '0' && line[k] <= '9';
            value = value * 10 + (more ? line[k] - '0' : 0);
        }
        return value;
    }
    return -1;
}

static void understand(void) {
    int32_t rpm = number('s', 0), takes = number('a', 2), error = number('e', 0);
    if (length == LONGEST || line[0] != 's' || rpm < 0 || rpm > 60000 || error < 0 || error > 9)
        return;
    drive = (link_state){.any = true, .heard_at = hal_millis()};
    drive.rpm = (uint16_t)rpm;
    drive.takes_ma = takes < 0 ? 0 : takes * 10;
    drive.error = (uint8_t)error;
}

void link_listen(void) {
    for (int c; (c = hal_uart_get(BOARD_LINK)) >= 0;) {
        if (c == '\n') {
            understand();
            length = 0;
        } else if (length < LONGEST) {
            line[length++] = (char)c;
        }
    }
}

void link_work(uint16_t rpm) {
    if (!open)
        return;
    link_listen();
    if (hal_millis() - said_at >= SAY_MS) {
        said_at = hal_millis();
        say(rpm);
    }
}
