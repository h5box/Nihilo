/* STMicroelectronics VL53L1X behavioral model (DS12385 Rev 8).
 *
 * Models 16-bit big-endian I2C register map (address 0x29, Model ID 0x010F = 0xEA,
 * Module Type 0x0110 = 0xCC), XSHUT active-low standby (5 uA) and 1.2 ms firmware boot
 * (0x00E5 bit 0), AVDDVCSEL droop check under 16 mA active ranging, short (1300 mm) vs
 * long (4000 mm) distance mode via VCSEL_PERIOD_A (0x0060), and open-drain GPIO1 interrupt. */
#include "nh_model.h"

#define REGMAP_POINTER 2
#define REGMAP_NEXT 1
#define REGMAP_LAST 0x011f
#define REGMAP_WRAP 0x0000
#include "model/regmap/regmap.h"

#include <math.h>

#define BOOT_TIME (1200 * NH_US) /* DS12385 pp. 10-11: tBOOT = 1.2 ms max */
#define BUDGET_TIME (20 * NH_MS) /* Fast 50 Hz autonomous ranging cycle */
#define AMPS_HW_STBY 5e-6        /* Table 15: 5 uA typ */
#define AMPS_SW_STBY 6e-6        /* Table 15: 6 uA typ */
#define AMPS_RANGING 16e-3       /* Table 15: 16 mA typ active ranging (AVDD + AVDDVCSEL) */

enum {
    REG_GPIO_HV = 0x0030,
    REG_TIO_STAT = 0x0031,
    REG_VCSEL_A = 0x0060,
    REG_INT_CLR = 0x0086,
    REG_START = 0x0087,
    REG_RANGE_STAT = 0x0089,
    REG_RANGE_MM = 0x0096,
    REG_FW_STAT = 0x00e5,
};

typedef struct chip {
    regmap map;
    bool awake;
    bool running;
    bool irq;
    bool vcsel_fault;
    nh_time boot_at;
    nh_time sample_at;
    nh_time vcsel_check_at;
} chip;

static void update_gpio1(nh_part *p, chip *c) {
    bool active_low = (regmap_get(p, &c->map, REG_GPIO_HV) & 0x10u) != 0;
    uint8_t tio = (active_low ? (c->irq ? 0u : 1u) : (c->irq ? 1u : 0u));
    regmap_set(p, &c->map, REG_TIO_STAT, tio);
    if (c->awake && c->irq && active_low)
        nh_drive(p, PIN_GPIO1, NH_LOW);
    else
        nh_drive(p, PIN_GPIO1, NH_Z);
}

static void update_loads(nh_part *p, const chip *c) {
    if (!nh_level(p, PIN_XSHUT)) {
        nh_tune(p, ELEM_SELF_AMPS, AMPS_HW_STBY);
        nh_tune(p, ELEM_VCSEL_AMPS, 0.0);
    } else if (c->running && !c->irq) {
        nh_tune(p, ELEM_SELF_AMPS, 2e-3);
        nh_tune(p, ELEM_VCSEL_AMPS, AMPS_RANGING - 2e-3);
    } else {
        nh_tune(p, ELEM_SELF_AMPS, AMPS_SW_STBY);
        nh_tune(p, ELEM_VCSEL_AMPS, 0.0);
    }
}

static void schedule(nh_part *p, const chip *c) {
    nh_time next = c->boot_at;
    if (c->sample_at < next)
        next = c->sample_at;
    if (c->vcsel_check_at < next)
        next = c->vcsel_check_at;
    nh_wake_at(p, next);
}

static void arm_next(nh_part *p, chip *c) {
    c->sample_at = nh_now(p) + BUDGET_TIME;
    c->vcsel_check_at = nh_now(p) + 100 * NH_US;
    update_loads(p, c);
    schedule(p, c);
}

static void finish_measure(nh_part *p, chip *c) {
    double dist_mm = nh_stimulus(p, STIM_DISTANCE) * 1e3;
    /* STSW-IMG009 ULD: VCSEL_PERIOD_A <= 0x07 selects Short mode (1.3 m), else Long mode (4.0 m). */
    double max_mm = regmap_get(p, &c->map, REG_VCSEL_A) <= 0x07u ? 1300.0 : 4000.0;
    uint16_t mm;
    uint8_t status;
    if (dist_mm >= 40.0 && dist_mm <= max_mm) {
        mm = (uint16_t)lround(dist_mm);
        status = 0x09u; /* Valid range */
    } else {
        mm = 0u;
        status = 0x04u; /* Out of bounds / signal fail */
    }
    regmap_set(p, &c->map, REG_RANGE_MM, mm);
    regmap_set(p, &c->map, REG_RANGE_STAT, status);
    c->irq = true;
    c->sample_at = NH_NEVER;
    update_gpio1(p, c);
    update_loads(p, c);
}

static void enter_standby(nh_part *p, chip *c) {
    c->awake = false;
    c->running = false;
    c->irq = false;
    c->boot_at = NH_NEVER;
    c->sample_at = NH_NEVER;
    c->vcsel_check_at = NH_NEVER;
    regmap_reset(p, &c->map, 0);
    update_gpio1(p, c);
    update_loads(p, c);
    schedule(p, c);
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
    chip *c = state;
    if (address == REG_START) {
        if ((value & 0xffu) == 0x40u) {
            c->running = true;
            if (!c->irq)
                arm_next(p, c);
        } else if ((value & 0xffu) == 0x00u) {
            c->running = false;
            c->sample_at = NH_NEVER;
            c->vcsel_check_at = NH_NEVER;
            update_loads(p, c);
            schedule(p, c);
        }
    } else if (address == REG_INT_CLR && (value & 0x01u)) {
        c->irq = false;
        update_gpio1(p, c);
        if (c->running)
            arm_next(p, c);
        else
            update_loads(p, c);
    } else if (address == REG_GPIO_HV) {
        update_gpio1(p, c);
    }
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    *c = (chip){.boot_at = NH_NEVER, .sample_at = NH_NEVER, .vcsel_check_at = NH_NEVER};
    regmap_reset(p, &c->map, 0);
    if (nh_level(p, PIN_XSHUT))
        c->boot_at = nh_now(p) + BOOT_TIME;
    update_gpio1(p, c);
    update_loads(p, c);
    schedule(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin != PIN_XSHUT)
        return;
    if (!high) {
        enter_standby(p, c);
    } else if (!c->awake && c->boot_at == NH_NEVER) {
        c->boot_at = nh_now(p) + BOOT_TIME;
        update_loads(p, c);
        schedule(p, c);
    }
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (c->boot_at <= now) {
        c->boot_at = NH_NEVER;
        c->awake = true;
        regmap_set(p, &c->map, REG_FW_STAT, 0x01u);
        update_loads(p, c);
    }
    if (c->vcsel_check_at <= now) {
        c->vcsel_check_at = NH_NEVER;
        double vv = nh_volts(p, PIN_AVDDVCSEL);
        if (c->running && vv < 2.55 && !c->vcsel_fault) {
            c->vcsel_fault = true;
            nh_fault(
                p,
                "VL53L1X AVDDVCSEL drooped to %.2f V during ranging (minimum 2.6 V): feed AVDDVCSEL directly from AVDD",
                vv);
        }
    }
    if (c->sample_at <= now)
        finish_measure(p, c);
    schedule(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    if (!c->awake)
        return false;
    return regmap_start(p, state, &c->map, read);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (!c->awake)
        return false;
    return regmap_write(p, state, &c->map, byte);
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

const nh_model vl53l1x_model = {
    .name = "vl53l1x",
    .state_size = sizeof(chip),
    .power = power,
    .edge = edge,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
