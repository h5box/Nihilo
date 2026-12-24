/* The hub on its board: 500 times a second hub.c gets the line of the stop, and in between whatever comes in. */
#include "board.h"
#include "hal_can.h"
#include "hal_half.h"
#include "hal_usb.h"
#include "hub.h"

enum {
    TICK_US = 1000000 / HUB_HERTZ,
    CAN_HERTZ = 1000000,
    CAN_FAST_HERTZ = 5000000,
    SERVO_BAUD = 1000000,
    WATCHDOG_MS = 200,
    /* The bus is empty again within a tick. Commands that wait longer reach a joint that wakes up late, and are not
     * true any more. */
    STUCK_TICKS = 2,
};

static hub arm;
static bool full; /* a frame found no room */

void board_frame(const joint_can_frame *f) {
    hal_can_frame out = {.id = f->id, .fd = true, .fast = true, .length = f->length};
    for (int i = 0; i < f->length; i++)
        out.data[i] = f->data[i];
    if (hal_can_send(BOARD_JOINTS, &out))
        full = true;
}

void board_servos(const uint8_t *bytes, size_t n) {
    hal_half_write(BOARD_SERVOS, bytes, n);
}

void board_say(const char *text) {
    (void)hal_usb_puts(BOARD_COMPUTER, text);
}

/* With empty queues. */
static bool join_bus(void) {
    return !hal_can_init(BOARD_JOINTS, CAN_HERTZ, CAN_FAST_HERTZ) && !hal_can_accept(BOARD_JOINTS, 0, 0, false);
}

static void listen(void) {
    hal_can_frame f;
    while (hal_can_get(BOARD_JOINTS, &f)) {
        if (f.extended || f.remote)
            continue;
        joint_can_frame in = {.id = (uint16_t)f.id, .length = f.length};
        for (int i = 0; i < f.length; i++)
            in.data[i] = f.data[i];
        hub_frame(&arm, &in);
    }
    int byte;
    while ((byte = hal_half_get(BOARD_SERVOS)) >= 0)
        hub_servo_byte(&arm, (uint8_t)byte);
    while ((byte = hal_usb_get(BOARD_COMPUTER)) >= 0)
        hub_char(&arm, (char)byte);
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_SUPPLY, HAL_OUT);
    hal_pin_write(BOARD_SUPPLY, false);
    hal_pin_mode(BOARD_STATUS, HAL_OUT);
    hal_pin_mode(BOARD_CHAIN, HAL_IN);
    hub_init(&arm);
    if (hal_half_init(BOARD_SERVOS, SERVO_BAUD, HAL_NO_PIN) || !join_bus()) {
        /* Clocks that this chip does not have: a board that was never right. The arm stays without a supply. */
        hal_pin_write(BOARD_STATUS, true);
        for (;;)
            hal_idle();
    }
    hal_usb_init(BOARD_COMPUTER);
    hal_watchdog_start(WATCHDOG_MS);
    hal_pin_write(BOARD_SUPPLY, true);

    uint32_t due = hal_micros(), stuck = 0;
    for (;;) {
        listen();
        const uint32_t now = hal_micros();
        if ((int32_t)(now - due) < 0) {
            hal_idle();
            continue;
        }
        /* Somebody at the other end of the USB cable may have kept it: what is missed is not made up for. */
        due = now - due > TICK_US ? now + TICK_US : due + TICK_US;
        full = false;
        hub_tick(&arm, hal_pin_read(BOARD_CHAIN));
        stuck = full ? stuck + 1 : 0;
        if (stuck == STUCK_TICKS) {
            (void)join_bus();
            stuck = 0;
        }
        hal_pin_write(BOARD_STATUS, arm.group.state == JOINT_GROUP_ON);
        hal_watchdog_feed();
    }
}
