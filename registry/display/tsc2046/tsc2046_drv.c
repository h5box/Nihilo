#include "tsc2046_drv.h"

enum { START = 0x80, SINGLE = 0x04, REF_ON = 0x02, ADC_ON = 0x01 };
enum {
    TEMP0 = 0 << 4,
    READ_Y = 1 << 4,
    VBAT = 2 << 4,
    READ_Z1 = 3 << 4,
    READ_Z2 = 4 << 4,
    READ_X = 5 << 4,
    AUX = 6 << 4,
    TEMP1 = 7 << 4
};

/* The foils touch if the voltage at Z1 is above this, and are the same finger if two readings are not further
 * apart than that. */
#define LEAST 60
#define NEAR 60

#define MOST 14

/* Conversions one after the other: the next control byte goes out while the end of a result comes in. A result
 * is a clock without a bit, twelve bits and three zeros. */
static int convert(const tsc2046 *t, const uint8_t *control, uint16_t *value, int n) {
    uint8_t b[2 * MOST + 1] = {0};
    for (int i = 0; i < n; i++)
        b[2 * i] = START | control[i];
    spi_hand_exchange(&t->wires, b, b, (size_t)(2 * n + 1));
    int e = HAL_OK;
    for (int i = 0; i < n; i++) {
        const uint8_t *r = b + 2 * i + 1;
        value[i] = (uint16_t)((r[0] << 8 | r[1]) >> 3);
        if (r[0] & 0x80 || r[1] & 7)
            e = HAL_ENACK;
    }
    return e;
}
static int one(const tsc2046 *t, uint8_t control, uint16_t *value) {
    return convert(t, &control, value, 1);
}
/* The first turns the reference on, which has to load what hangs at VREF through 250 ohm. */
static int millivolts(const tsc2046 *t, uint8_t channel, int32_t *mv) {
    uint16_t v;
    int e = one(t, TEMP0 | SINGLE | REF_ON | ADC_ON, &v);
    if (e != HAL_OK)
        return e;
    hal_delay_us(200);
    e = one(t, channel | SINGLE | REF_ON | ADC_ON, &v);
    *mv = (int32_t)(((uint32_t)v * 2500 + 2048) / 4096);
    return e;
}
/* A last one that turns the reference off and lets it look for fingers. */
static int sleep(const tsc2046 *t) {
    uint16_t v;
    return one(t, READ_Y, &v);
}

int tsc2046_init(tsc2046 *t, hal_pin cs, hal_pin dclk, hal_pin din, hal_pin dout) {
    t->wires = (spi_hand){.cs = cs, .sck = dclk, .mosi = din, .miso = dout};
    spi_hand_init(&t->wires);
    int32_t mv;
    int e = millivolts(t, TEMP0, &mv), f = sleep(t);
    if (e != HAL_OK || f != HAL_OK)
        return HAL_ENACK;
    return mv > 400 && mv < 800 ? HAL_OK : HAL_ENACK;
}

static int32_t apart(uint16_t a, uint16_t b) {
    return a > b ? a - b : b - a;
}
int tsc2046_read(const tsc2046 *t, tsc2046_touch *r) {
    /* The first of each kind lets the foils settle. The last one goes to sleep. */
    static const uint8_t ask[] = {READ_Z1 | ADC_ON, READ_Z1 | ADC_ON, READ_Z2 | ADC_ON, READ_Z2 | ADC_ON,
                                  READ_X | ADC_ON,  READ_X | ADC_ON,  READ_Y | ADC_ON,  READ_Y | ADC_ON,
                                  READ_X | ADC_ON,  READ_X | ADC_ON,  READ_Y | ADC_ON,  READ_Y | ADC_ON,
                                  READ_Z1 | ADC_ON, READ_Z1};
    uint16_t v[sizeof ask];
    *r = (tsc2046_touch){0};
    if (convert(t, ask, v, sizeof ask) != HAL_OK)
        return HAL_ENACK;
    uint16_t z1 = v[1], z2 = v[3], x = v[5], y = v[7], x2 = v[9], y2 = v[11], again = v[13];
    if (z1 < LEAST && again < LEAST)
        return HAL_OK;
    if (z1 < LEAST || again < LEAST || apart(x, x2) > NEAR || apart(y, y2) > NEAR)
        return HAL_ELATE;
    r->pressed = true;
    r->x = (uint16_t)((x + x2) / 2);
    r->y = (uint16_t)((y + y2) / 2);
    /* Equation 3. */
    r->contact = z2 > z1 ? (uint32_t)r->x * (uint32_t)(z2 - z1) / z1 : 0;
    return HAL_OK;
}

int tsc2046_battery_mv(const tsc2046 *t, int32_t *mv) {
    int e = millivolts(t, VBAT, mv), f = sleep(t);
    *mv *= 4;
    return e != HAL_OK ? e : f;
}
int tsc2046_aux_mv(const tsc2046 *t, int32_t *mv) {
    int e = millivolts(t, AUX, mv), f = sleep(t);
    return e != HAL_OK ? e : f;
}
int tsc2046_decidegrees(const tsc2046 *t, int32_t *t10) {
    static const uint8_t ask[] = {TEMP0 | SINGLE | REF_ON | ADC_ON, TEMP1 | SINGLE | REF_ON | ADC_ON};
    uint16_t v[2];
    int32_t mv;
    int e = millivolts(t, TEMP0, &mv);
    if (e == HAL_OK)
        e = convert(t, ask, v, 2);
    if (e != HAL_OK || (e = sleep(t)) != HAL_OK)
        return e;
    /* 2.573 K for each mV between the two, of which a step is 2500 / 4096. */
    *t10 = (v[1] - v[0]) * 15704 / 1000 - 2732;
    return HAL_OK;
}
