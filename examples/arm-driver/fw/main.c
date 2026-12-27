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
    /* A computer that got no answer a few times leaves the board alone until its cable is pulled. Only until one
     * has been there: to one that sleeps it would look like the board coming and going all night. */
    REPLUG_US = 3000000,
    SHUNT_MICROOHMS = 2000,
    /* The monitor sees the supply behind a diode that feeds the board: 0.7 V to 0.9 V. */
    DIODE_MV = 800,
    /* A short that is there when the switch closes slowly heats it: until the capacitors are full
     * nothing takes more than this. Not 12 A, though the servos' supply would then come up with 7.6 A on it: the
     * transistor would carry 9.7 A while 12.6 V across it fall to 0 within 4 ms, 0.22 J. That is as if it bore the
     * whole for 2 ms, for which the diagram "safe operating area" of the BSC014N06NS (rev. 2.1, page 4) gives
     * some 10 A with a case of 25 C, and less with a warm one. */
    CLOSING_MA = 8000,
    CLOSING_US = 20000,
    LOOK_AFTER_US = 1000000,
};

static guard arm;
static bool supplied, watched;
static uint32_t limit_ma, closed_at, looked_after;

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
/* When something holds SCL down each word to the monitor waits 5 ms, several times in a row: too long for the computer
 * that asks what is wrong. Nobody else speaks on this bus, so between two words SCL is up. */
static bool reachable(void) {
    return hal_pin_read(BOARD_SENSE.scl);
}

/* The monitor opens the switch above this by itself. */
static bool limit(uint32_t ma) {
    if (ina226_alert_above(BOARD_SENSE, BOARD_MONITOR_ADDRESS, (int32_t)ma * SHUNT_MICROOHMS))
        return false;
    limit_ma = ma;
    return true;
}

void board_servo_supply(bool on) {
    if (on && !reachable()) {
        watched = false;
    } else if (on) {
        ina226_alerted(BOARD_SENSE, BOARD_MONITOR_ADDRESS); /* what was too much once is over */
        watched = limit(CLOSING_MA);
        closed_at = hal_micros();
    }
    supplied = on && watched;
    hal_pin_write(BOARD_SUPPLY, supplied);
}

void board_second_switch(bool may_close) {
    hal_pin_write(BOARD_DISARM, !may_close);
}

static bool start_monitor(void) {
    return !ina226_start(BOARD_SENSE, BOARD_MONITOR_ADDRESS, INA226_140US, INA226_MEAN_1) && limit(RAIL_SHORT_MA);
}

/* A chip that has lost its supply for a moment measures as before, but opens nothing any more. */
static bool still_guards(void) {
    return ina226_guards(BOARD_SENSE, BOARD_MONITOR_ADDRESS, (int32_t)limit_ma * SHUNT_MICROOHMS) == 1;
}

static void measure(uint32_t now) {
    static bool held; /* SCL, the last time: once may be a spark */
    int32_t mv, nv;
    const bool up = reachable();
    if (!up)
        watched &= !held;
    else if (!watched)
        watched = start_monitor();
    else if (ina226_read(BOARD_SENSE, BOARD_MONITOR_ADDRESS, &mv, &nv))
        watched = false;
    else
        guard_supply(&arm, (uint32_t)(mv + DIODE_MV), nv / SHUNT_MICROOHMS, now);
    held = !up;
    if (up && watched && supplied && limit_ma != RAIL_SHORT_MA && now - closed_at >= CLOSING_US)
        watched = limit(RAIL_SHORT_MA);
    if (up && watched && now - looked_after >= LOOK_AFTER_US) {
        looked_after = now;
        watched = still_guards();
    }
    if (!watched)
        guard_supply_unknown(&arm, now);
    /* The firmware says on, and the line says off: that was the monitor. */
    if (supplied && hal_pin_read(BOARD_CHAIN) && !hal_pin_read(BOARD_PERMITTED))
        guard_short(&arm, now);
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_SUPPLY, HAL_OUT);
    hal_pin_write(BOARD_DISARM, true);
    hal_pin_mode(BOARD_DISARM, HAL_OUT);
    hal_pin_mode(BOARD_PARTED, HAL_IN);
    hal_pin_mode(BOARD_STATUS, HAL_OUT);
    hal_pin_mode(BOARD_CHAIN, HAL_IN);
    hal_pin_mode(BOARD_PERMITTED, HAL_IN);
    hal_pin_mode(BOARD_BUTTON, HAL_IN_PULLUP);
    hal_i2c_init(BOARD_SENSE, I2C_HZ);
    hal_usb_init(BOARD_COMPUTER);
    hal_half_init(BOARD_BUS, BUS_BAUD, BOARD_SENDS);
    guard_start(&arm, hal_reset_reason() != HAL_RESET_POWER, hal_micros());
    hal_watchdog_start(WATCHDOG_MS);

    bool pressed = false, computer = false, met = false;
    uint32_t edge = hal_micros(), measured = edge, looked = edge, alone = edge;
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
            if (pressed) {
                guard_button(&arm, now);
                if (!computer)
                    hal_usb_replug(BOARD_COMPUTER);
            }
        }
        if (now - measured >= MEASURE_US) {
            measured = now;
            measure(now);
        }
        if (now - looked >= LOOK_FOR_COMPUTER_US) {
            looked = now;
            computer = hal_usb_connected(BOARD_COMPUTER);
            met |= computer;
            if (!met && now - alone >= REPLUG_US) {
                alone = now;
                hal_usb_replug(BOARD_COMPUTER);
            }
        }
        guard_second(&arm, !hal_pin_read(BOARD_PARTED), now);
        guard_step(&arm, hal_pin_read(BOARD_CHAIN), computer, now);
        if (!heard)
            pass_on();
        hal_pin_write(BOARD_STATUS, arm.state == GUARD_RUN);
    }
}
