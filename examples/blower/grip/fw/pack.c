#include "pack.h"

#include "board.h"
#include "bq769x0_drv.h"
#include "hal.h"

/* Three cells hang at the inputs 1, 2 and 5; those between are tied together (SLUSBK2I, 8.3.1.4). */
static const uint8_t input[CELLS] = {0, 1, 4};

/* 2 mohm. The driver takes the step below: 22.2 A for 1.28 s are too much current, 44.4 A for 70 us are a short
 * circuit. */
static const bq769x0_limits limits = {
    .low_mv = LEAST_MV,
    .high_mv = MOST_MV,
    .discharge_ma = 25000,
    .discharge_ms = 1280,
    .short_ma = 45000,
    .short_us = 70,
};

/* Semitec 103AT-2, page 13: 27.28 kohm at 0 C, 17.96 at 10, 5.827 at 40, 4.160 at 50, 3.020 at 60. Between two points
 * of the table the logarithm is a straight line. */
enum {
    OHMS_0C = 27280,
    OHMS_3C = 24070,
    OHMS_42C = 5447,
    OHMS_45C = 4923,
    OHMS_57C = 3325,
    OHMS_60C = 3020,
    OHMS_OPEN = 330000, /* -50 C: one of its legs is off */
};

enum {
    CELL_MOHM = 30,      /* 17 at once by the maker's curves, and as much again within minutes: an estimate */
    WAY_MOHM = 35,       /* the transistor between plus and the uppermost input, through which the charger charges */
    NO_CELL_LOW = 1000,  /* mV */
    NO_CELL_HIGH = 4500, /* mV */
    EVEN_MV = 5,
    UNEVEN_MV = 12,
    TEST_LOOKS = 3, /* the readings of 250 ms, the first of which began before the load came */
};

pack_state pack;
static bq769x0 monitor = {.bus = BOARD_BUS, .address = 0x08, .inputs = 5, .shunt_microohms = 2000};
static uint8_t loaded; /* the inputs whose transistors are shut */
static uint8_t tests;

static void load(uint8_t inputs) {
    if (inputs != loaded && bq769x0_balance(&monitor, inputs) == HAL_OK)
        loaded = inputs;
}

/* The monitor sleeps until somebody lifts its TS1 above 1 V for 2 ms. */
pack_trouble pack_wake(void) {
    pack = (pack_state){0};
    loaded = 0;
    hal_pin_write(BOARD_BOOT, true);
    hal_pin_mode(BOARD_BOOT, HAL_OUT);
    hal_sleep_ms(4);
    hal_pin_mode(BOARD_BOOT, HAL_IN);
    hal_sleep_ms(10);
    hal_i2c_init(BOARD_BUS, 100000);
    for (int tries = 0; tries < 3; tries++)
        if (bq769x0_setup(&monitor, &limits) == HAL_OK)
            return PACK_GOOD;
    return PACK_SILENT;
}

pack_trouble pack_look(void) {
    bq769x0_reading r;
    if (bq769x0_read(&monitor, &r) != HAL_OK && bq769x0_read(&monitor, &r) != HAL_OK)
        return PACK_SILENT;
    if (r.status & (BQ769X0_SHORT | BQ769X0_DISCHARGE_CURRENT | BQ769X0_CELL_LOW | BQ769X0_UPSET))
        return PACK_OPENED;
    if (r.stack_mv < NO_CELL_LOW)
        return PACK_GOOD; /* it has measured nothing yet */
    pack.known = true;
    pack.gives_ma = -r.milliamps;
    pack.ohms = r.thermistor_ohms[0];
    pack.low = UINT16_MAX;
    pack.high = pack.sum = 0;
    for (int i = 0; i < CELLS; i++) {
        int32_t mv = r.cell_mv[input[i]];
        if (i == CELLS - 1 && pack.gives_ma < 0)
            mv += pack.gives_ma * WAY_MOHM / 1000;
        pack.cell[i] = (uint16_t)(mv < 0 ? 0 : mv);
        pack.sum = (uint16_t)(pack.sum + pack.cell[i]);
        pack.low = pack.cell[i] < pack.low ? pack.cell[i] : pack.low;
        pack.high = pack.cell[i] > pack.high ? pack.cell[i] : pack.high;
    }
    return pack.low < NO_CELL_LOW || pack.high > NO_CELL_HIGH ? PACK_WIRES : PACK_GOOD;
}

bool pack_connect(bool motor, bool charger) {
    /* What it has once found wrong keeps the ways open until it is told that somebody has read it. */
    return bq769x0_clear(&monitor, 0x7f) == HAL_OK && bq769x0_switch(&monitor, charger, motor) == HAL_OK;
}

void pack_test_begin(void) {
    tests = 1;
    load(1u << input[1]);
}

/* The transistor of the middle cell draws 20 mA through its two wires. On a loose one it pulls both inputs together. */
pack_test_result pack_test(void) {
    if (!tests)
        return PACK_SOUND;
    if (!pack.known)
        return PACK_TESTS;
    if (pack.low < NO_CELL_LOW || pack.high > NO_CELL_HIGH) {
        load(0);
        tests = 0;
        return PACK_LOOSE;
    }
    if (tests++ < TEST_LOOKS)
        return PACK_TESTS;
    load(0);
    tests = 0;
    return PACK_SOUND;
}

bool pack_is_even(void) {
    return pack.high - pack.low <= (loaded ? EVEN_MV : UNEVEN_MV);
}

void pack_balance(bool on) {
    uint8_t inputs = 0;
    for (int i = 0; on && !pack_is_even() && i < CELLS; i++)
        if (pack.cell[i] == pack.high)
            inputs = (uint8_t)(1u << input[i]);
    load(inputs);
}

uint16_t pack_rest(void) {
    int32_t mv = pack.low + pack.gives_ma * CELL_MOHM / 1000;
    return (uint16_t)(mv < 0 ? 0 : mv);
}

/* INR-18650-P30B at rest: 3.25 V with a fifth in it, 3.56, 3.78 and 3.98 V with two, three and four. */
uint8_t pack_fifths(void) {
    static const uint16_t from[] = {3250, 3560, 3780, 3980};
    uint8_t n = 1;
    while (n < 5 && pack_rest() >= from[n - 1])
        n++;
    return n;
}

static bool between(uint32_t warm, uint32_t cold) {
    return pack.ohms > warm && pack.ohms < cold;
}

bool pack_may_charge(bool begun) {
    return begun ? between(OHMS_45C, OHMS_0C) : between(OHMS_42C, OHMS_3C);
}

/* Without its thermistor it does not run either: nobody would know how warm the cells get. */
bool pack_may_run(bool begun) {
    return between(begun ? OHMS_60C : OHMS_57C, OHMS_OPEN);
}

void pack_sleep(void) {
    load(0);
    bq769x0_ship(&monitor);
    /* The 2.5 V at which the two wires hang are gone now; nothing may stand against that. */
    hal_pin_write(BOARD_BUS.sda, false);
    hal_pin_write(BOARD_BUS.scl, false);
    hal_pin_mode(BOARD_BUS.sda, HAL_OUT);
    hal_pin_mode(BOARD_BUS.scl, HAL_OUT);
}
