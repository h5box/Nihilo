#include "heat.h"

#include "board.h"
#include "hal_timer.h"
#include "husb238_drv.h"

enum {
    MOST_MS = 92,      /* of a turn; the rest belongs to the thermocouple */
    SETTLE_MS = 2,     /* the amplifier comes back from 3.3 V */
    SPARE_PERCENT = 1, /* between what a tip takes and what the charger gives */
    LOOKS = 8,
};

/* The fit of packages/pen/tip: what flows between heater and tip and into the air. */
static const float BETWEEN = 0.2f, INTO_AIR = 0.025f;
/* What the heater of a tip holds, and how much power an error of tip and of heater asks for: with these both errors are
 * gone as if by two time constants of half a second, once the heater is not at its limit. A light tip takes less power
 * for it. */
typedef struct {
    float heater, by_tip, by_heater;
} kind;
static const kind LONG = {0.8f, 12.8f, 2.8f}, SHORT = {0.625f, 7.3f, 2.1f};
/* A short tip has 6.2 to 6.5 ohm, a long one 7.8 to 8.7. */
static const float SHORT_OHMS = 7.1f, SHORT_LEAST = 6.2f, BY_TIME = 1.0f;
/* An estimate, see packages/pen/tip. */
static const float UV_PER_DEGREE = 25, GAIN = 221;
/* The fuse of 28 milliohms, the transistor of 15, and copper. */
static const float WAY = 0.05f;
static const float TURN_S = HEAT_TURN_MS / 1000.0f;

static volatile uint8_t left_ms;
static heat_state state;
static float ohms, heater, integral, last, mean_watts, began_at;
static uint8_t volts_agreed, full_turns;
static bool settled;

static void tick(void *context) {
    (void)context;
    if (left_ms && !--left_ms)
        hal_pin_write(BOARD_HEAT, false);
}

static float volts(hal_adc in) {
    uint32_t sum = 0;
    for (int i = 0; i < LOOKS; i++)
        sum += hal_adc_read(in);
    return (float)sum * (float)hal_supply_mv() * (1.0f / (1000.0f * LOOKS * 65535.0f));
}

/* 10 kohm with B = 3380 K below 10 kohm, in steps of 10 C from 0 C on. */
static float handle(void) {
    static const uint16_t AT[] = {48390, 42321, 35926, 29713, 24083, 19254, 15275, 12086, 9574, 7614};
    uint16_t x = hal_adc_read(BOARD_COLD);
    if (x >= AT[0])
        return 0;
    for (int i = 1; i < 10; i++)
        if (x >= AT[i])
            return 10.0f * ((float)i - (float)(x - AT[i]) / (float)(AT[i - 1] - AT[i]));
    return 90;
}

static heat_state stop(heat_state why) {
    left_ms = 0;
    hal_pin_write(BOARD_HEAT, false);
    hal_pin_write(BOARD_ARM, false);
    return state = why;
}

/* 8 mA through the heater, less what the thermocouple in the same wire gives: a tip at 300 C seems 15 % more ohm
 * otherwise. 0: it is not there. */
static float measure(void) {
    float couple = volts(BOARD_PEEK);
    hal_pin_write(BOARD_PROBE, true);
    hal_sleep_ms(5);
    float seen = volts(BOARD_PEEK), supply = (float)hal_supply_mv() / 1000;
    hal_pin_write(BOARD_PROBE, false);
    hal_sleep_ms(2);
    /* The diode has 0.69 V, the pin up to 50 ohm. */
    return seen > 0.5f ? 0 : (seen - couple) * (330 + 50) / (supply - 0.69f - seen);
}

/* Both transistors have to open: each alone must leave the tip without a volt, and only both together heat. */
static bool switches(void) {
    bool good = true;
    hal_pin_write(BOARD_HEAT, true);
    hal_sleep_ms(4);
    good = good && volts(BOARD_PEEK) < 0.3f;
    hal_pin_write(BOARD_HEAT, false);
    hal_pin_write(BOARD_ARM, true);
    hal_sleep_ms(4);
    good = good && volts(BOARD_PEEK) < 0.3f;
    return good;
}

/* The highest voltage of which this tip does not take more than the charger gives. */
static bool agree(void) {
    static const uint8_t OFFERS[] = {20, 15, 12, 9};
    int has = 0;
    int32_t milliamps = 0;
    for (int i = 0; i < 80 && !has; i++) {
        husb238_contract(BOARD_BUS, BOARD_PD_ADDRESS, &has, &milliamps);
        hal_sleep_ms(10);
    }
    for (unsigned i = 0; has && i < sizeof OFFERS; i++) {
        if (husb238_offer(BOARD_BUS, BOARD_PD_ADDRESS, OFFERS[i], &milliamps) || milliamps <= 0 ||
            (float)OFFERS[i] * (1000 + 10 * SPARE_PERCENT) > (ohms + WAY) * (float)milliamps)
            continue;
        if (has != OFFERS[i] && husb238_ask(BOARD_BUS, BOARD_PD_ADDRESS, OFFERS[i]))
            return false;
        for (int turn = 0; turn < 100; turn++) {
            hal_sleep_ms(10);
            if (!husb238_contract(BOARD_BUS, BOARD_PD_ADDRESS, &has, &milliamps) && has == OFFERS[i]) {
                volts_agreed = OFFERS[i];
                return true;
            }
        }
        return false;
    }
    return false;
}

void heat_init(void) {
    hal_pin_write(BOARD_HEAT, false);
    hal_pin_mode(BOARD_HEAT, HAL_OUT);
    hal_pin_write(BOARD_ARM, false);
    hal_pin_mode(BOARD_ARM, HAL_OUT);
    hal_pin_write(BOARD_PROBE, false);
    hal_pin_mode(BOARD_PROBE, HAL_OUT);
    hal_pin_mode(BOARD_CUT, HAL_IN);
    hal_every(1000, tick, NULL);
    hal_sleep_ms(20);
    ohms = measure();
    if (ohms < 3 || ohms > 30) {
        stop(HEAT_NO_TIP);
        return;
    }
    /* The measurement may be off by a tenth: the diode, the pin, the converter at 40 mV. None of these tips has less
     * than 6.2, so what seems a little less has that. Should it have less all the same, the charger switches off. */
    if (ohms > SHORT_LEAST * 0.9f && ohms < SHORT_LEAST)
        ohms = SHORT_LEAST;
    /* First of all, at whatever the charger gives: a switch that no longer opens shows nowhere else, and then the other
     * one is alone. */
    if (!switches()) {
        stop(HEAT_SWITCH);
        return;
    }
    if (!agree())
        stop(HEAT_WEAK);
}

/* It heats with all it has and stays cold, or it was 60 degrees hotter a tenth of a second ago. */
static bool blind(float tip, bool full) {
    bool jumps = settled && (tip - last > 60 || last - tip > 60);
    last = tip;
    settled = true;
    if (!full || tip > 150) {
        full_turns = 0;
        return jumps;
    }
    if (!full_turns++)
        began_at = tip;
    if (full_turns < 40)
        return jumps;
    full_turns = 0;
    return jumps || tip - began_at < 15;
}

heat_view heat_turn(int16_t wanted) {
    static float given; /* watts in the turn that has just ended */
    static uint8_t shown;
    const kind *is = ohms < SHORT_OHMS ? &SHORT : &LONG;
    while (left_ms)
        hal_idle();
    hal_sleep_ms(SETTLE_MS);
    const float cold = handle(), loud = volts(BOARD_HOT), supply = volts(BOARD_VOLTS) * (115.0f / 15.0f);
    const float tip = cold + loud * (1e6f / (UV_PER_DEGREE * GAIN));
    if (state == HEAT_FINE && hal_pin_read(BOARD_CUT))
        stop(HEAT_CUT_OFF);
    /* More than the circuit beside allows, and more than it can have got to: nothing closes the way through the tip any
     * more. */
    if (state == HEAT_FINE && loud > 2.45f)
        stop(HEAT_NO_TIP);
    if (state == HEAT_FINE && blind(tip, given > 0.85f * supply * supply / ohms))
        stop(HEAT_BLIND);

    /* Whoever takes the tip out because of that reads what is true now. It stays off all the same. */
    if (state == HEAT_BLIND && loud > 2.45f)
        state = HEAT_NO_TIP;

    heater += (given - BETWEEN * (heater - tip)) * (TURN_S / is->heater);
    if (!shown)
        heater = tip;
    shown = 1;
    given = 0;
    if (state == HEAT_FINE && wanted) {
        float most = supply * supply / ohms * MOST_MS / HEAT_TURN_MS;
        float hold = INTO_AIR * ((float)wanted - cold), missing = (float)wanted - tip;
        float watts =
            hold + integral + is->by_tip * missing + is->by_heater * ((float)wanted + hold / BETWEEN - heater);
        if (watts > 0 && watts < most && missing < 15 && missing > -15)
            /* What a joint took is given back sooner than it was learned: nobody wants the tip hotter when it is gone.
             */
            integral += (missing < -2 && integral > 0 ? 10 : 1) * BY_TIME * missing * TURN_S;
        watts = watts < 0 ? 0 : watts > most ? most : watts;
        int ms = (int)(watts / most * MOST_MS + 0.5f);
        given = most * (float)ms / MOST_MS;
        if (ms) {
            left_ms = (uint8_t)ms;
            hal_pin_write(BOARD_HEAT, true);
        }
    } else {
        integral = 0;
    }
    mean_watts += (given - mean_watts) * TURN_S;
    return (heat_view){state, (int16_t)(tip + 0.5f), (uint8_t)(mean_watts + 0.5f), volts_agreed};
}
