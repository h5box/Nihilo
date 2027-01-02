#include "pack.h"

#include "board.h"
#include "bq769x0_drv.h"
#include "hal.h"

/* Three cells hang at the inputs 1, 2 and 5; those between are tied together (SLUSBK2I, 8.3.1.4). */
static const uint8_t input[CELLS] = {0, 1, 4};

/* 2 mohm. The driver takes the step below: 22.2 A for 1.28 s are too much current, 33.3 A for 70 us are a short
 * circuit. The motor board takes 20 A for a moment when its capacitors fill. */
static const bq769x0_limits limits = {
    .low_mv = LEAST_MV,
    .high_mv = MOST_MV,
    .discharge_ma = 25000,
    .discharge_ms = 1280,
    .short_ma = 35000,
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
    ROUND_MS = 250, /* in which the monitor measures everything once */
    LOAD_LOOKS = 2, /* so many rounds later a load shows: the first of them began before it came */
    TRY_MS = 300,   /* 5 mA lift 132 uF to 1.5 V within 50 ms */
    TRY_STEP_MS = 5,
    LIFT_MS = 20,  /* and on from the 0.7 V that the pin can tell to twice as much */
    CLOSE_MS = 10, /* 40 uA at the least bring 57 nF to 2.5 V within 4 ms, and the switch is closed */
};

pack_state pack;
static bq769x0 monitor = {.bus = BOARD_BUS, .address = 0x08, .inputs = 5, .shunt_microohms = 2000};
static uint8_t loaded; /* the inputs whose transistors are shut */
static bool unsettled; /* the last load has ended a moment ago */
static uint32_t ended_at;
static uint8_t tests; /* the next reading of a test, from 1; 0: none runs */
static pack_wires wires;

/* While a cell is loaded the monitor lets go of it before it measures. When the load ends in the middle of a round,
 * that round may still measure with it, and its numbers stand there until the next one has replaced them. */
static void load(uint8_t inputs) {
    if (inputs == loaded || bq769x0_balance(&monitor, inputs) != HAL_OK)
        return;
    loaded = inputs;
    unsettled = !inputs;
    ended_at = hal_millis();
}

/* While the monitor sleeps, the 2.5 V at which its two wires hang are not there. They stay low until it is awake: let
 * go of, they would creep up with that supply, 160 us long, and nothing may stand against it once it is gone. Never as
 * outputs that push: hal_i2c_init() writes a high level first, and they would lift the wires to 3.3 V for a moment. */
static void hold_bus(void) {
    hal_pin_write(BOARD_BUS.scl, false);
    hal_pin_write(BOARD_BUS.sda, false);
    hal_pin_mode(BOARD_BUS.scl, HAL_OUT_OPEN_DRAIN);
    hal_pin_mode(BOARD_BUS.sda, HAL_OUT_OPEN_DRAIN);
}

/* The monitor sleeps until somebody lifts its TS1 above 1 V for 2 ms. */
pack_trouble pack_wake(void) {
    pack = (pack_state){0};
    tests = 0;
    hold_bus();
    hal_pin_write(BOARD_BOOT, true);
    hal_pin_mode(BOARD_BOOT, HAL_OUT);
    hal_sleep_ms(4);
    hal_pin_mode(BOARD_BOOT, HAL_ANALOG);
    hal_sleep_ms(10);
    hal_i2c_init(BOARD_BUS, 100000);
    for (int tries = 0; tries < 3; tries++)
        if (bq769x0_setup(&monitor, &limits) == HAL_OK) {
            load(0);
            (void)bq769x0_balance(&monitor, 0); /* it may have been awake, and after a reset nobody remembers a load */
            return PACK_GOOD;
        }
    return PACK_SILENT;
}

bool pack_has_news(void) {
    static const uint8_t sys_stat = 0;
    uint8_t status = 0;
    if (hal_i2c_write_read(monitor.bus, monitor.address, &sys_stat, 1, &status, 1) != HAL_OK)
        return true;
    return status & BQ769X0_NEW_CURRENT && bq769x0_clear(&monitor, BQ769X0_NEW_CURRENT) == HAL_OK;
}

pack_trouble pack_look(void) {
    bq769x0_reading r;
    if (bq769x0_read(&monitor, &r) != HAL_OK && bq769x0_read(&monitor, &r) != HAL_OK)
        return PACK_SILENT;
    if (r.status & (BQ769X0_SHORT | BQ769X0_DISCHARGE_CURRENT | BQ769X0_UPSET))
        return PACK_OPENED;
    if (unsettled && hal_millis() - ended_at < 2 * ROUND_MS - ROUND_MS / 10)
        return PACK_GOOD;
    unsettled = false;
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
    if (pack.low < NO_CELL_LOW || pack.high > NO_CELL_HIGH) {
        wires = PACK_LOOSE;
        return PACK_WIRES;
    }
    return r.status & BQ769X0_CELL_LOW ? PACK_EMPTY : PACK_GOOD;
}

bool pack_connect(bool motor, bool charger) {
    /* What it has once found wrong keeps the ways open until it is told that somebody has read it. */
    bool done = bq769x0_clear(&monitor, 0x7f) == HAL_OK && bq769x0_switch(&monitor, charger, motor) == HAL_OK;
    if (motor && done)
        hal_sleep_ms(CLOSE_MS);
    /* From now on nothing lifts OUT but the switch itself: once it is down it stays down. */
    hal_pin_mode(BOARD_TRY, HAL_ANALOG);
    return done;
}

/* Over a resistor and a diode, so the pin never sees the pack. As an input its pull-up reads what stands behind the
 * diode, half a volt higher: high from 1.2 V on. The switch closes only while OUT has 1 V, so a good one stays lifted
 * until pack_connect() lets go of it. */
bool pack_may_connect(void) {
    bool high = false;
    for (int ms = 0; ms < TRY_MS && !high; ms += TRY_STEP_MS) {
        hal_pin_write(BOARD_TRY, true);
        hal_pin_mode(BOARD_TRY, HAL_OUT);
        hal_sleep_ms(TRY_STEP_MS);
        hal_pin_mode(BOARD_TRY, HAL_IN_PULLUP);
        hal_delay_us(20);
        high = hal_pin_read(BOARD_TRY);
    }
    hal_pin_mode(BOARD_TRY, high ? HAL_OUT : HAL_ANALOG);
    if (high)
        hal_sleep_ms(LIFT_MS);
    return high;
}

void pack_test_begin(void) {
    tests = 1;
    wires = PACK_TESTS;
}

/* The transistor of a cell pulls its two inputs together with 2 mA through their resistors. A wire that holds is back
 * before the monitor measures; a loose one stays there. The middle cell is left out: with the wire below it loose it
 * would lift that input above the 7.2 V that it bears. The first look is one without a load, for exchanged wires
 * read wrong at once. */
pack_wires pack_test(void) {
    if (!tests)
        return wires;
    if (!pack.known)
        return PACK_TESTS;
    bool loose = pack.low < NO_CELL_LOW || pack.high > NO_CELL_HIGH;
    if (!loose && tests <= 2 * LOAD_LOOKS) {
        if (tests == 1)
            load(1u << input[0]);
        else if (tests == 1 + LOAD_LOOKS)
            load(1u << input[CELLS - 1]);
        tests++;
        return PACK_TESTS;
    }
    load(0);
    tests = 0;
    return wires = loose ? PACK_LOOSE : PACK_SOUND;
}

bool pack_is_sound(void) {
    return wires == PACK_SOUND;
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
    pack.known = false;
    load(0);
    bq769x0_ship(&monitor);
    hold_bus();
}
