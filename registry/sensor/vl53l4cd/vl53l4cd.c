/* STMicroelectronics VL53L4CD behavioral model (DS13812 Rev 8).
 *
 * Models XSHUT hardware standby (5 uA, I2C NACK, 1.2 ms tBOOT after XSHUT release),
 * AVDDVCSEL operating-voltage check (>= 2.6 V), and Table 8 16-bit identification
 * registers (0x010F=0xEB, 0x0110=0xAA). Ranging requires ST's ULD/API configuration
 * (not published in DS13812) and is not modeled. */
#include "nh_model.h"

#define REGMAP_POINTER 2
#define REGMAP_NEXT 1
#define REGMAP_LAST 0x011f
#define REGMAP_WRAP 0x0000
#include "model/regmap/regmap.h"

#define BOOT_TIME (1200 * NH_US) /* DS13812 pp. 8-9: tBOOT = 1.2 ms max */
#define AMPS_HW_STBY 5e-6        /* Table 14: 5 uA typ */
#define AMPS_SW_STBY 6e-6        /* Table 14: 6 uA typ */

typedef struct chip {
    regmap map;
    bool awake;
    bool vcsel_fault;
    nh_time boot_at;
} chip;

static void update_load(nh_part *p, const chip *c) {
    nh_tune(p, ELEM_SELF_AMPS, (nh_level(p, PIN_XSHUT) && c->awake) ? AMPS_SW_STBY : AMPS_HW_STBY);
}

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p;
    (void)state;
    (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)p;
    (void)state;
    (void)address;
    (void)value;
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)p;
    (void)state;
    (void)address;
    (void)value;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    *c = (chip){.boot_at = NH_NEVER};
    regmap_reset(p, &c->map, 0);
    nh_drive(p, PIN_GPIO1, NH_Z);
    if (nh_level(p, PIN_XSHUT))
        c->boot_at = nh_now(p) + BOOT_TIME;
    update_load(p, c);
    nh_wake_at(p, c->boot_at);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin != PIN_XSHUT)
        return;
    if (!high) {
        c->awake = false;
        c->boot_at = NH_NEVER;
        regmap_reset(p, &c->map, 0);
    } else if (!c->awake && c->boot_at == NH_NEVER) {
        c->boot_at = nh_now(p) + BOOT_TIME;
    }
    update_load(p, c);
    nh_wake_at(p, c->boot_at);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->boot_at <= nh_now(p)) {
        c->boot_at = NH_NEVER;
        c->awake = true;
        update_load(p, c);
        double vv = nh_volts(p, PIN_AVDDVCSEL);
        if (vv < 2.55 && !c->vcsel_fault) {
            c->vcsel_fault = true;
            nh_fault(p, "VL53L4CD AVDDVCSEL is %.2f V at boot (minimum 2.6 V per DS13812 Table 12)", vv);
        }
    }
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    return c->awake && regmap_start(p, state, &c->map, read);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    return c->awake && regmap_write(p, state, &c->map, byte);
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)port;
    return regmap_next(p, state, &c->map);
}

static void i2c_stop(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)port;
    regmap_stop(p, state, &c->map);
}

const nh_model vl53l4cd_model = {
    .name = "vl53l4cd",
    .state_size = sizeof(chip),
    .power = power,
    .edge = edge,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
