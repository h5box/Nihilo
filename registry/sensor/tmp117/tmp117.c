/* TI TMP117, after the datasheet SNOSD82D. The registers stand in registers.csv; what
 * EEPROM1 to 3 hold differs from chip to chip, there it is made up.
 *
 * Left out: the answer to the SMBus alert command, since the runtime calls a part by its
 * own address only; the warming by its own current; and the EEPROM keeps what is
 * programmed into it over a reset, but not without supply. */
#include "nh_model.h"

#include "model/regmap/regmap.h"

enum { RESULT = 0, CONFIG = 1, HIGH_LIMIT = 2, LOW_LIMIT = 3, UNLOCK = 4, OFFSET = 7 };

/* Of the configuration register. */
enum {
    HIGH_ALERT = 0x8000,
    LOW_ALERT = 0x4000,
    DATA_READY = 0x2000,
    EEPROM_BUSY = 0x1000,
    MODE = 0x0c00,
    SHUTDOWN = 0x0400,
    ONE_SHOT = 0x0c00,
    THERM = 0x0010,
    ACTIVE_HIGH = 0x0008,
    SHOWS_READY = 0x0004,
    SOFT_RESET = 0x0002,
};
/* Of the unlock register. */
enum { UNLOCKED = 0x8000, UNLOCK_BUSY = 0x4000 };

enum { GENERAL_RESET = 0x06 };

/* Typical currents at 3.3 V (section 6.5). */
#define CONVERTING_AMPS 135e-6
#define STANDBY_AMPS 1.25e-6
#define SHUTDOWN_AMPS 0.15e-6
#define PROGRAMMING_AMPS 240e-6

#define DEGREES_PER_BIT 0.0078125
#define LOAD_TIME (1500 * NH_US)
#define SOFT_RESET_TIME (2 * NH_MS)
#define PROGRAMMING_TIME (7 * NH_MS)

typedef struct chip {
    regmap map;
    uint64_t eeprom[REGMAP_ROWS];
    nh_time loaded, converted, next, programmed; /* when that is done, or NH_NEVER */
    uint32_t noise;
    bool warned;
} chip;

/* A knob, whatever somebody has set it to. */
static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

/* Between -1 and 1, one third in the root mean square. */
static double scatter(chip *c) {
    double sum = 0;
    for (int i = 0; i < 3; i++) {
        c->noise ^= c->noise << 13;
        c->noise ^= c->noise >> 17;
        c->noise ^= c->noise << 5;
        sum += c->noise / 2147483648.0 - 1;
    }
    return sum / 3;
}

/* What section 6.5 allows the TMP117 (not the M and N) to be off by. */
static double accuracy(double celsius) {
    if (celsius >= -20 && celsius <= 50)
        return 0.1;
    if (celsius >= -40 && celsius <= 70)
        return 0.15;
    if (celsius >= -40 && celsius <= 100)
        return 0.2;
    return celsius >= -55 && celsius <= 125 ? 0.25 : 0.3;
}

/* ------------------------------------------------------------------ the chip */

static unsigned config(nh_part *p, const chip *c) {
    return (unsigned)regmap_get(p, &c->map, CONFIG);
}
static void change(nh_part *p, chip *c, unsigned address, unsigned bits, bool on) {
    uint64_t v = regmap_get(p, &c->map, address);
    regmap_set(p, &c->map, address, on ? v | bits : v & ~(uint64_t)bits);
}

static void update(nh_part *p, chip *c) {
    unsigned now = config(p, c);
    bool alert = now & (now & SHOWS_READY ? DATA_READY : HIGH_ALERT | LOW_ALERT);
    bool high = alert == !!(now & ACTIVE_HIGH);
    nh_drive(p, PIN_ALERT, high ? NH_Z : NH_LOW);

    bool idle = c->loaded == NH_NEVER && c->converted == NH_NEVER;
    double amps = !idle ? CONVERTING_AMPS : c->next != NH_NEVER ? STANDBY_AMPS : SHUTDOWN_AMPS;
    nh_load(p, PIN_VDD, amps + (c->programmed != NH_NEVER ? PROGRAMMING_AMPS : 0));

    nh_time first = c->loaded;
    first = c->converted < first ? c->converted : first;
    first = c->next < first ? c->next : first;
    first = c->programmed < first ? c->programmed : first;
    nh_wake_at(p, first);
}

static int averaged(unsigned config) {
    static const int COUNT[] = {1, 8, 32, 64};
    return COUNT[config >> 5 & 3];
}

/* Table 7-7: the cycle lasts as long as its conversions, or as CONV says. */
static nh_time cycle(unsigned config, nh_time converting) {
    static const double MS[] = {15.5, 125, 250, 500, 1000, 4000, 8000, 16000};
    nh_time wanted = (nh_time)(MS[config >> 7 & 7] * NH_MS);
    return wanted > converting ? wanted : converting;
}

static void convert(nh_part *p, chip *c) {
    unsigned now = config(p, c);
    double one = 15.5 + 2 * knob(p, STIM_SLOWNESS, 0, 1);
    nh_time all = (nh_time)(one * averaged(now) * NH_MS);
    c->converted = nh_now(p) + all;
    c->next = (now & MODE) == ONE_SHOT ? NH_NEVER : nh_now(p) + cycle(now, all);
    if (regmap_get(p, &c->map, UNLOCK) & UNLOCKED && !c->warned) {
        c->warned = true;
        nh_note(p, "it converts while the EEPROM is unlocked, which the datasheet advises against");
    }
}

/* What the mode asks for, from now on. Whether a write that leaves the mode as it is
 * starts the cycle anew is not published; here it does. */
static void begin(nh_part *p, chip *c) {
    c->converted = c->next = NH_NEVER;
    if ((config(p, c) & MODE) != SHUTDOWN)
        convert(p, c);
}

static int limited(double bits) {
    double rounded = bits + (bits < 0 ? -0.5 : 0.5);
    return rounded < -32768 ? -32768 : rounded > 32767 ? 32767 : (int)rounded;
}
static int read_signed(nh_part *p, const chip *c, unsigned address) {
    return (int16_t)regmap_get(p, &c->map, address);
}

static void finish_conversion(nh_part *p, chip *c) {
    unsigned now = config(p, c);
    double celsius = knob(p, STIM_TEMPERATURE, -100, 200);
    celsius += knob(p, STIM_DEVIATION, -10, 10) * accuracy(celsius);
    /* Figures 6-6 and 6-7: 3 bits up and down alone, one as the mean of eight. */
    double noise = (averaged(now) > 1 ? 1 : 3) * scatter(c) * knob(p, STIM_NOISE, 0, 100);
    int result = limited(celsius / DEGREES_PER_BIT + noise + read_signed(p, c, OFFSET));
    regmap_set(p, &c->map, RESULT, (uint16_t)result);

    int high = read_signed(p, c, HIGH_LIMIT), low = read_signed(p, c, LOW_LIMIT);
    if (result > high)
        change(p, c, CONFIG, HIGH_ALERT, true);
    if (now & THERM && result < low)
        change(p, c, CONFIG, HIGH_ALERT, false);
    if (!(now & THERM) && result < low)
        change(p, c, CONFIG, LOW_ALERT, true);
    change(p, c, CONFIG, DATA_READY, true);
    if ((now & MODE) == ONE_SHOT)
        change(p, c, CONFIG, MODE & ~SHUTDOWN, false);
    c->converted = NH_NEVER;
}

/* From the EEPROM into the registers, as after power-up. */
static void reload(nh_part *p, chip *c, nh_time time) {
    unsigned pointer = c->map.pointer;
    regmap_reset(p, &c->map, pointer);
    for (int i = 0; i < REGMAP_ROWS; i++)
        c->map.value[i] = c->eeprom[i];
    change(p, c, CONFIG, EEPROM_BUSY, true);
    change(p, c, UNLOCK, UNLOCK_BUSY, true);
    c->loaded = nh_now(p) + time;
    c->converted = c->next = c->programmed = NH_NEVER;
}

static void set_idle_eeprom(nh_part *p, chip *c) {
    change(p, c, CONFIG, EEPROM_BUSY, false);
    change(p, c, UNLOCK, UNLOCK_BUSY, false);
}

/* What was written goes into the EEPROM as well. */
static void program(nh_part *p, chip *c, unsigned address) {
    if (c->programmed != NH_NEVER) {
        nh_fault(p, "write while the EEPROM is being programmed, which takes 7 ms");
        return;
    }
    uint64_t value = regmap_get(p, &c->map, address);
    if (address == CONFIG)
        value &= 0x07fc; /* without MOD1, which cannot be stored, and the flags */
    c->eeprom[regmap_own(p, address)] = value;
    c->programmed = nh_now(p) + PROGRAMMING_TIME;
    change(p, c, CONFIG, EEPROM_BUSY, true);
    change(p, c, UNLOCK, UNLOCK_BUSY, true);
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)value;
    if (address == RESULT)
        change(p, c, CONFIG, DATA_READY, false);
    if (address == CONFIG && !(config(p, c) & THERM))
        change(p, c, CONFIG, HIGH_ALERT | LOW_ALERT, false);
    update(p, c);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (c->loaded != NH_NEVER) {
        /* Limits and configuration are what the EEPROM says until it has started. */
        if (address != UNLOCK) {
            nh_note(p, "write to register %u in the first 1.5 ms, which is ignored", address);
            int i = regmap_own(p, address);
            c->map.value[i] = c->eeprom[i] | (address == CONFIG ? EEPROM_BUSY : 0);
        }
        return;
    }
    if (address == CONFIG) {
        if (value & SOFT_RESET) {
            reload(p, c, SOFT_RESET_TIME);
            update(p, c);
            return;
        }
        if ((value & MODE) == (MODE & ~SHUTDOWN)) /* reads back as 00 */
            change(p, c, CONFIG, MODE, false);
        if (value & THERM)
            change(p, c, CONFIG, LOW_ALERT, false);
        begin(p, c);
    }
    if (address != UNLOCK && address <= 8 && regmap_get(p, &c->map, UNLOCK) & UNLOCKED)
        program(p, c, address);
    update(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (nh_level(p, PIN_ADD0))
        nh_fault(p, "ADD0 is high: it answers at 0x49 then, and this part is described with 0x48");
    c->noise = 0x5eed117;
    regmap_reset(p, &c->map, RESULT);
    for (int i = 0; i < REGMAP_ROWS; i++)
        c->eeprom[i] = c->map.value[i];
    reload(p, c, LOAD_TIME);
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (c->programmed <= now) {
        c->programmed = NH_NEVER;
        set_idle_eeprom(p, c);
    }
    if (c->loaded <= now) {
        c->loaded = NH_NEVER;
        set_idle_eeprom(p, c);
        begin(p, c);
    }
    if (c->converted <= now)
        finish_conversion(p, c);
    if (c->next <= now)
        convert(p, c);
    update(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    return regmap_start(p, state, &((chip *)state)->map, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    return regmap_write(p, state, &((chip *)state)->map, byte);
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return regmap_next(p, state, &((chip *)state)->map);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    regmap_stop(p, state, &((chip *)state)->map);
}

static bool i2c_general(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    if (byte != GENERAL_RESET)
        return false;
    reload(p, state, LOAD_TIME);
    update(p, state);
    return true;
}

const nh_model tmp117 = {
    .name = "tmp117",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
    .i2c_general = i2c_general,
};
