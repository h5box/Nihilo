/* STMicroelectronics VL53L0X behavioral model (DS11555 Rev 6).
 *
 * Models XSHUT hardware standby (5 uA, I2C NACK, 1.2 ms boot after XSHUT release),
 * AVDDVCSEL rail integrity under active 19 mA ranging load, single-shot and continuous
 * 33 ms ranging cycles, 30..2000 mm indoor range limits, and open-drain GPIO1 interrupt. */
#include "nh_model.h"

#define REGMAP_NEXT 1
#define REGMAP_LAST 0xff
#define REGMAP_WRAP 0x00
#include "model/regmap/regmap.h"

#include <math.h>

#define BOOT_TIME (1200 * NH_US) /* DS11555 pp. 10-11: tBOOT = 1.2 ms max */
#define BUDGET_TIME (33 * NH_MS) /* Table 10/12 default timing budget: 33 ms */
#define AMPS_HW_STBY 5e-6        /* Table 10: 5 uA typ */
#define AMPS_SW_STBY 6e-6        /* Table 10: 6 uA typ */
#define AMPS_RANGING 19e-3       /* Table 10: 19 mA typ active ranging (AVDD + AVDDVCSEL) */

enum {
    REG_START = 0x00,
    REG_INT_CFG = 0x0a,
    REG_INT_CLR = 0x0b,
    REG_INT_STAT = 0x13,
    REG_RANGE_STAT = 0x14,
    REG_RANGE_MM = 0x1e,
    REG_GPIO_HV = 0x84,
};

typedef struct chip {
    regmap map;
    bool awake;      /* XSHUT high and tBOOT elapsed */
    bool ranging;    /* active measurement in flight */
    bool continuous; /* back-to-back ranging mode */
    bool irq;        /* new sample ready, waiting for clear */
    bool vcsel_fault;
    nh_time boot_at;
    nh_time sample_at;
    nh_time vcsel_check_at;
} chip;

static void update_gpio1(nh_part *p, const chip *c) {
    if (!c->awake || !c->irq) {
        nh_drive(p, PIN_GPIO1, NH_Z);
        return;
    }
    uint8_t cfg = (uint8_t)regmap_get(p, &c->map, REG_INT_CFG);
    if ((cfg & 0x07u) != 0x04u) {
        nh_drive(p, PIN_GPIO1, NH_Z);
        return;
    }
    /* GPIO_HV_MUX_ACTIVE_HIGH bit 4 = 1 -> active-low open-drain interrupt (default 0x11). */
    bool active_low = (regmap_get(p, &c->map, REG_GPIO_HV) & 0x10u) != 0;
    nh_drive(p, PIN_GPIO1, active_low ? NH_LOW : NH_Z);
}

static void update_loads(nh_part *p, const chip *c) {
    if (!nh_level(p, PIN_XSHUT)) {
        nh_tune(p, ELEM_SELF_AMPS, AMPS_HW_STBY);
        nh_tune(p, ELEM_VCSEL_AMPS, 0.0);
    } else if (c->ranging) {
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

static void start_measure(nh_part *p, chip *c) {
    c->ranging = true;
    c->sample_at = nh_now(p) + BUDGET_TIME;
    c->vcsel_check_at = nh_now(p) + 100 * NH_US;
    update_loads(p, c);
    schedule(p, c);
}

static void finish_measure(nh_part *p, chip *c) {
    double dist_mm = nh_stimulus(p, STIM_DISTANCE) * 1e3;
    uint16_t mm;
    uint8_t status;
    if (dist_mm >= 30.0 && dist_mm <= 2000.0) {
        mm = (uint16_t)lround(dist_mm);
        status = (11u << 3) | 0x01u; /* Range Valid (11) */
    } else {
        mm = 8190u;
        status = (4u << 3) | 0x01u; /* Phase / out of range */
    }
    regmap_set(p, &c->map, REG_RANGE_MM, mm);
    regmap_set(p, &c->map, REG_RANGE_STAT, status);
    regmap_set(p, &c->map, REG_INT_STAT, 0x04u);
    c->irq = true;
    c->sample_at = NH_NEVER;
    if (c->continuous) {
        start_measure(p, c);
    } else {
        c->ranging = false;
        update_loads(p, c);
    }
    update_gpio1(p, c);
}

static void enter_standby(nh_part *p, chip *c) {
    c->awake = false;
    c->ranging = false;
    c->continuous = false;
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
        if (value & 0x02u) {
            c->continuous = true;
            if (!c->ranging)
                start_measure(p, c);
        } else if (value & 0x01u) {
            c->continuous = false;
            start_measure(p, c);
        } else {
            c->continuous = false;
            c->ranging = false;
            c->sample_at = NH_NEVER;
            c->vcsel_check_at = NH_NEVER;
            update_loads(p, c);
            schedule(p, c);
        }
    } else if (address == REG_INT_CLR && (value & 0x01u)) {
        c->irq = false;
        regmap_set(p, &c->map, REG_INT_STAT, 0x00u);
        update_gpio1(p, c);
    } else if (address == REG_INT_CFG || address == REG_GPIO_HV) {
        update_gpio1(p, c);
    }
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    *c = (chip){.boot_at = NH_NEVER, .sample_at = NH_NEVER, .vcsel_check_at = NH_NEVER};
    regmap_reset(p, &c->map, 0);
    if (nh_level(p, PIN_XSHUT)) {
        c->boot_at = nh_now(p) + BOOT_TIME;
    }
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
        update_loads(p, c);
    }
    if (c->vcsel_check_at <= now) {
        c->vcsel_check_at = NH_NEVER;
        double vv = nh_volts(p, PIN_AVDDVCSEL);
        if (c->ranging && vv < 2.55 && !c->vcsel_fault) {
            c->vcsel_fault = true;
            nh_fault(
                p,
                "VL53L0X AVDDVCSEL drooped to %.2f V during ranging (minimum 2.6 V): feed AVDDVCSEL directly from AVDD",
                vv);
        }
    }
    if (c->sample_at <= now) {
        finish_measure(p, c);
    }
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

const nh_model vl53l0x_model = {
    .name = "vl53l0x",
    .state_size = sizeof(chip),
    .power = power,
    .edge = edge,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
