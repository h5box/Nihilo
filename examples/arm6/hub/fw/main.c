/* The hub on its board: 500 times a second hub.c gets the line of the stop, and in between whatever comes in. */
#include "board.h"
#include "hal_can.h"
#include "hal_half.h"
#include "hal_usb.h"
#include "hub.h"
#include "ina237_drv.h"

enum {
    TICK_US = 1000000 / HUB_HERTZ,
    CAN_HERTZ = 1000000,
    CAN_FAST_HERTZ = 5000000,
    SERVO_BAUD = 1000000,
    WATCHDOG_MS = 200,
    /* The bus is empty again within a tick. Commands that wait longer reach a joint that wakes up late, and are not
     * true any more. */
    STUCK_TICKS = 2,
    I2C_HERTZ = 400000,
    /* The monitor is asked 100 times a second. */
    LOOK_TICKS = 5,
    SHUNT_MICROOHMS = 2000,
    /* A short that is there when the switch closes slowly heats it: until the capacitors are full nothing takes
     * more than this. Afterwards the joints may take 11 A for good and more for a moment; the fuse bears 15 A. */
    CLOSING_MA = 8000,
    RUNNING_MA = 20000,
    MILLIVOLTS = 3300,
};

static hub arm;
static bool full; /* a frame found no room */
static rail_sight see;
static bool measured;    /* the monitor is set up */
static int32_t limit_ma; /* what it opens the switch at */

static int32_t through(hal_adc in, uint32_t top, uint32_t low) {
    return (int32_t)((uint64_t)hal_adc_read(in) * MILLIVOLTS * (top + low) / low / 65535);
}

static bool set_limit(int32_t ma) {
    if (limit_ma == ma)
        return true;
    /* mA times milliohm are microvolts. */
    if (ina237_alert_above(BOARD_SENSE, BOARD_MONITOR_ADDRESS, INA237_41MV, ma * (SHUNT_MICROOHMS / 1000)))
        return false;
    limit_ma = ma;
    return true;
}

static bool start_monitor(void) {
    limit_ma = 0;
    return !ina237_start(BOARD_SENSE, BOARD_MONITOR_ADDRESS, INA237_41MV, INA237_50US, INA237_MEAN_1);
}

/* An open switch means the lower limit, and that what was too much once is over. */
static void look_at_supply(const hub *h, bool closed) {
    int32_t uv, nv;
    if (!measured)
        measured = start_monitor();
    if (measured)
        measured = set_limit(rail_is_up(&h->rail) ? RUNNING_MA : CLOSING_MA) &&
                   !ina237_read(BOARD_SENSE, BOARD_MONITOR_ADDRESS, INA237_41MV, &uv, &nv) &&
                   (closed || ina237_alerted(BOARD_SENSE, BOARD_MONITOR_ADDRESS) >= 0);
    if (measured)
        see.out_mv = uv / 1000;
}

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

/* It lives when it blinks: short flashes while the arm is off, long ones while it is held, quick ones when somebody has
 * to do something. */
static bool lamp(uint32_t ticks) {
    const uint32_t ms = ticks * (1000 / HUB_HERTZ);
    if (arm.group.state == JOINT_GROUP_STOPPED || arm.rail.state >= RAIL_SHORTED || arm.servos_shorted || !arm.proven)
        return ms % 200 < 100;
    return ms % 1000 < (arm.group.state == JOINT_GROUP_ON ? 900 : 100);
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_SUPPLY, HAL_OUT);
    hal_pin_write(BOARD_SUPPLY, false);
    hal_pin_mode(BOARD_WRIST, HAL_OUT);
    hal_pin_write(BOARD_WRIST, true);
    hal_pin_mode(BOARD_STATUS, HAL_OUT);
    hal_pin_mode(BOARD_CHAIN, HAL_IN);
    hal_pin_mode(BOARD_PERMITTED, HAL_IN);
    hub_init(&arm);
    if (hal_half_init(BOARD_SERVOS, SERVO_BAUD, HAL_NO_PIN) || !join_bus()) {
        /* Clocks that this chip does not have: a board that was never right. The arm stays without a supply. */
        hal_pin_write(BOARD_STATUS, true);
        for (;;)
            hal_idle();
    }
    hal_usb_init(BOARD_COMPUTER);
    hal_i2c_init(BOARD_SENSE, I2C_HERTZ);
    hal_watchdog_start(WATCHDOG_MS);

    uint32_t due = hal_micros(), stuck = 0, ticks = 0;
    bool closed = false;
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
        see.chain = hal_pin_read(BOARD_CHAIN);
        /* The firmware says on, and the line says off: that is the monitor. */
        see.tripped = closed && !hal_pin_read(BOARD_PERMITTED);
        see.in_mv = through(BOARD_VOLTS_IN, BOARD_RVIN_TOP_OHMS, BOARD_RVIN_LOW_OHMS);
        arm.servos_mv = through(BOARD_VOLTS_SERVOS, BOARD_RVSERVO_TOP_OHMS, BOARD_RVSERVO_LOW_OHMS);
        if (ticks % LOOK_TICKS == 0)
            look_at_supply(&arm, closed);
        /* Never closed with the higher limit. */
        see.known = measured && (closed || limit_ma == CLOSING_MA);
        closed = hub_tick(&arm, &see);
        hal_pin_write(BOARD_SUPPLY, closed);
        hal_pin_write(BOARD_WRIST, hub_feeds_servos(&arm));
        stuck = full ? stuck + 1 : 0;
        if (stuck == STUCK_TICKS) {
            (void)join_bus();
            stuck = 0;
        }
        hal_pin_write(BOARD_STATUS, lamp(ticks));
        ticks++;
        hal_watchdog_feed();
    }
}
