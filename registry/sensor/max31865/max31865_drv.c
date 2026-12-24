#include "max31865_drv.h"

enum { CONFIG = 0, RTD = 1, THRESHOLDS = 3, FAULTS = 7, WRITE = 0x80 };
enum { BIAS = 0x80, ONE_SHOT = 0x20, THREE_WIRES = 0x10, CYCLE_FIRST = 0x08, CYCLE_SECOND = 0x0c, CLEAR = 0x02 };

/* The capacitors at the inputs charge through the reference. */
#define SETTLE_MS 12

static void put(const max31865 *m, uint8_t address, uint8_t value) {
    uint8_t b[2] = {address | WRITE, value};
    spi_hand_exchange(&m->wires, b, NULL, sizeof b);
}
static uint8_t get(const max31865 *m, uint8_t address) {
    uint8_t b[2] = {address, 0};
    spi_hand_exchange(&m->wires, b, b, sizeof b);
    return b[1];
}
static uint8_t settings(const max31865 *m) {
    return (m->three_wires ? THREE_WIRES : 0) | (m->hz50 ? 1 : 0);
}

int max31865_init(max31865 *m, hal_pin cs, hal_pin sclk, hal_pin sdi, hal_pin sdo, bool three_wires, bool hz50) {
    m->wires = (spi_hand){.cs = cs, .sck = sclk, .mosi = sdi, .miso = sdo, .second = true};
    m->three_wires = three_wires;
    m->hz50 = hz50;
    spi_hand_init(&m->wires);
    /* An open sensor reads full scale, a shorted one next to nothing. */
    uint8_t limits[5] = {THRESHOLDS | WRITE, 0xff, 0xfc, 0x00, 0x80}, back[5] = {THRESHOLDS};
    spi_hand_exchange(&m->wires, limits, NULL, sizeof limits);
    spi_hand_exchange(&m->wires, back, back, sizeof back);
    bool same = true;
    for (int i = 1; i < 5; i++)
        same = same && back[i] == limits[i];
    put(m, CONFIG, settings(m) | CLEAR);
    return same && get(m, CONFIG) == settings(m) ? HAL_OK : HAL_ENACK;
}

int max31865_read(const max31865 *m, uint16_t *ratio, uint8_t *fault) {
    uint8_t s = settings(m), out[8] = {CONFIG}, b[8];
    put(m, CONFIG, BIAS | CLEAR | s);
    hal_sleep_ms(SETTLE_MS + 1);
    put(m, CONFIG, BIAS | ONE_SHOT | s);
    /* With a clock 5 % fast. */
    hal_sleep_ms(m->hz50 ? 72 : 60);
    spi_hand_exchange(&m->wires, out, b, sizeof b);
    put(m, CONFIG, s);
    *ratio = (uint16_t)(b[1 + RTD] << 8 | b[2 + RTD]) >> 1;
    *fault = get(m, FAULTS);
    /* The bit for the conversion is gone at once, and a result that never came is 0: a sensor that is
     * shorted gives that too, but with its fault. */
    if (b[1] != (BIAS | s))
        return HAL_ENACK;
    if (*fault)
        return HAL_EDATA;
    return *ratio ? HAL_OK : HAL_ETIMEOUT;
}

int max31865_look(const max31865 *m, uint8_t *fault) {
    uint8_t s = settings(m);
    put(m, CONFIG, BIAS | CLEAR | s);
    hal_sleep_ms(SETTLE_MS + 1);
    put(m, CONFIG, BIAS | CYCLE_FIRST | s);
    hal_sleep_ms(SETTLE_MS + 1);
    put(m, CONFIG, BIAS | CYCLE_SECOND | s);
    hal_sleep_ms(2);
    uint8_t config = get(m, CONFIG);
    *fault = get(m, FAULTS);
    put(m, CONFIG, s);
    if (config != (BIAS | s))
        return HAL_ENACK;
    return *fault ? HAL_EDATA : HAL_OK;
}

/* IEC 751 the other way round, at every 512th step of the converter, in 1/100 of a degree. */
static const int32_t DEGREES[] = {
    -24202, -22803, -21384, -19947, -18492, -17020, -15533, -14031, -12515, -10986, -9446, -7894, -6333,
    -4762,  -3183,  -1595,  0,      1603,   3214,   4832,   6458,   8093,   9735,   11386, 13045, 14712,
    16388,  18073,  19767,  21470,  23182,  24904,  26635,  28375,  30126,  31886,  33657, 35438, 37230,
    39032,  40845,  42669,  44505,  46352,  48211,  50082,  51965,  53861,  55769,  57690, 59625, 61573,
    63534,  65510,  67501,  69506,  71526,  73561,  75613,  77680,  79764,  81865,  83983, 86119,
};

int32_t max31865_centidegrees(uint16_t ratio) {
    unsigned last = sizeof DEGREES / sizeof DEGREES[0] - 2, i = ratio / 512;
    i = i > last ? last : i;
    int32_t from = DEGREES[i], up = DEGREES[i + 1] - from, rest = (int32_t)ratio - (int32_t)(i * 512);
    return from + (up * rest + 256) / 512;
}
