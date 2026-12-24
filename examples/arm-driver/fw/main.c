/* Arm driver: binds the guard to this board. */
#include "board.h"
#include "guard.h"
#include "hal_half.h"
#include "hal_usb.h"
#include "ina226_drv.h"

enum {
    BUS_BAUD = 1000000,
    I2C_HZ = 400000,
    WATCHDOG_MS = 500, /* without the firmware the arm has no supply: a reset lets the switch go */
    DEBOUNCE_US = 20000,
    MEASURE_US = 2000,
    LOOK_FOR_COMPUTER_US = 50000,
    SHUNT_MICROOHMS = 2000,
    /* The monitor sees the supply behind a diode that feeds the board: 0.65 V to 0.85 V. */
    DIODE_MV = 750,
};

static guard arm;
static bool supplied, watched;

/* For the computer, until the bus is silent for a moment: a packet of USB for each byte would be too many. */
static uint8_t answer[64];
static size_t answered;

static void pass_on(void) {
    if (answered)
        hal_usb_write(BOARD_COMPUTER, answer, answered);
    answered = 0;
}

void board_to_bus(const uint8_t *bytes, size_t n) {
    hal_half_write(BOARD_BUS, bytes, n);
}
void board_to_computer(const uint8_t *bytes, size_t n) {
    for (size_t i = 0; i < n; i++) {
        answer[answered++] = bytes[i];
        if (answered == sizeof answer)
            pass_on();
    }
}
void board_servo_supply(bool on) {
    if (on)
        ina226_alerted(BOARD_SENSE, BOARD_MONITOR_ADDRESS); /* what was too much once is over */
    hal_pin_write(BOARD_SUPPLY, on);
    supplied = on;
}

/* Everything it needs to open the switch at 20 A by itself. */
static bool start_monitor(void) {
    return !ina226_start(BOARD_SENSE, BOARD_MONITOR_ADDRESS, INA226_140US, INA226_MEAN_1) &&
           !ina226_alert_above(BOARD_SENSE, BOARD_MONITOR_ADDRESS, RAIL_SHORT_MA * SHUNT_MICROOHMS);
}

static void measure(uint32_t now) {
    int32_t mv, nv;
    if (!watched)
        watched = start_monitor();
    else if (ina226_read(BOARD_SENSE, BOARD_MONITOR_ADDRESS, &mv, &nv))
        watched = false;
    else
        guard_supply(&arm, (uint32_t)(mv + DIODE_MV), nv / SHUNT_MICROOHMS, now);
    if (!watched)
        guard_supply_unknown(&arm, now);
    /* The firmware says on, and the line says off: that was the monitor. */
    if (supplied && hal_pin_read(BOARD_CLOSED) && !hal_pin_read(BOARD_ALLOWED))
        guard_short(&arm, now);
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_SUPPLY, HAL_OUT);
    hal_pin_mode(BOARD_STATUS, HAL_OUT);
    hal_pin_mode(BOARD_CLOSED, HAL_IN);
    hal_pin_mode(BOARD_ALLOWED, HAL_IN);
    hal_pin_mode(BOARD_BUTTON, HAL_IN_PULLUP);
    hal_i2c_init(BOARD_SENSE, I2C_HZ);
    hal_usb_init(BOARD_COMPUTER);
    hal_half_init(BOARD_BUS, BUS_BAUD, BOARD_SENDS);
    guard_start(&arm, hal_micros());
    hal_watchdog_start(WATCHDOG_MS);

    bool pressed = false, computer = false;
    uint32_t edge = hal_micros(), measured = edge, looked = edge;
    for (;;) {
        const uint32_t now = hal_micros();
        hal_watchdog_feed();
        int byte;
        bool heard = false;
        while (guard_has_room(&arm) && (byte = hal_usb_get(BOARD_COMPUTER)) >= 0)
            guard_from_computer(&arm, (uint8_t)byte, now);
        while ((byte = hal_half_get(BOARD_BUS)) >= 0) {
            guard_from_bus(&arm, (uint8_t)byte, now);
            heard = true;
        }

        const bool down = !hal_pin_read(BOARD_BUTTON);
        if (down == pressed) {
            edge = now;
        } else if (now - edge >= DEBOUNCE_US) {
            pressed = down;
            edge = now;
            if (pressed)
                guard_button(&arm, now);
        }
        if (now - measured >= MEASURE_US) {
            measured = now;
            measure(now);
        }
        if (now - looked >= LOOK_FOR_COMPUTER_US) {
            looked = now;
            computer = hal_usb_connected(BOARD_COMPUTER);
        }
        guard_step(&arm, hal_pin_read(BOARD_CLOSED), computer, now);
        if (!heard)
            pass_on();
        hal_pin_write(BOARD_STATUS, arm.state == GUARD_RUN);
    }
}
