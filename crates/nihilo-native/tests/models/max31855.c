/* The MAX31855K and its driver against datasheet 19-5793, Rev 5. */
#include "max31855_drv.h"
#include "pins.h"

#include <string.h>

extern const nh_model max31855;

#define KELVIN 41.276e-6
#define OWN 0.6 /* of the model */

static bench *chip(double own, double far) {
    bench *b = bench_new(&max31855, 8);
    bench_stimulus(b, STIM_TEMPERATURE, own);
    bench_stimulus(b, STIM_ERROR, 0);
    bench_stimulus(b, STIM_OWN_ERROR, 0);
    bench_volts(b, PIN_VCC, 3.3);
    bench_volts(b, PIN_TM, OWN);
    bench_volts(b, PIN_TP, OWN + (far - own) * KELVIN);
    bench_wire(b, PIN_CS, NH_HIGH);
    bench_wire(b, PIN_SCK, NH_LOW);
    bench_power(b, true);
    pins_of(b, 0, 0);
    return b;
}

/* Figure 1: a bit stands after CS has fallen, the next after each falling edge. */
static uint32_t bits(bench *b, int n) {
    uint32_t in = 0;
    bench_wire(b, PIN_CS, NH_LOW);
    for (int i = 0; i < n; i++) {
        CHECK(bench_drives(b, PIN_SO) != NH_Z);
        in = in << 1 | (bench_drives(b, PIN_SO) == NH_HIGH);
        bench_wire(b, PIN_SCK, NH_HIGH);
        bench_wire(b, PIN_SCK, NH_LOW);
    }
    bench_wire(b, PIN_CS, NH_HIGH);
    CHECK(bench_drives(b, PIN_SO) == NH_Z);
    return in;
}
static uint32_t word(double own, double far) {
    bench *b = chip(own, far);
    bench_run(b, 210 * NH_MS);
    uint32_t in = bits(b, 32);
    /* 14 bits are enough for the temperature. */
    CHECK(bits(b, 14) == in >> 18);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return in;
}

/* Tables 4 and 5. */
static void the_tables(void) {
    static const struct {
        double celsius;
        unsigned bits;
    } FAR[] = {{1600, 0x1900}, {1000, 0x0fa0},  {100.75, 0x0193}, {25, 0x0064},
               {0, 0},         {-0.25, 0x3fff}, {-1, 0x3ffc},     {-250, 0x3c18}},
      NEAR[] = {{127, 0x7f0},     {100.5625, 0x649}, {25, 0x190},  {0, 0},
                {-0.0625, 0xfff}, {-1, 0xff0},       {-20, 0xec0}, {-55, 0xc90}};
    for (int i = 0; i < 8; i++) {
        CHECK(word(25, FAR[i].celsius) >> 18 == FAR[i].bits);
        CHECK((word(NEAR[i].celsius, 25) >> 4 & 0xfff) == NEAR[i].bits);
        CHECK((word(NEAR[i].celsius, 25) & 0x2000f) == 0);
    }
}

/* Table 2 and page 9. */
static void what_is_wrong_with_the_wires(void) {
    bench *b = chip(25, 25);
    bench_run(b, 210 * NH_MS);
    bench_volts(b, PIN_TP, 3.3);
    bench_run(b, 310 * NH_MS);
    CHECK(bits(b, 32) == (0x1fffu << 18 | 0x10000 | 0x190 << 4 | 1));
    bench_volts(b, PIN_TM, 0);
    bench_volts(b, PIN_TP, 0);
    bench_run(b, 410 * NH_MS);
    CHECK((bits(b, 32) & 0x1000f) == 0x10002);
    bench_volts(b, PIN_TM, 3.3);
    bench_volts(b, PIN_TP, 3.3);
    bench_run(b, 510 * NH_MS);
    CHECK((bits(b, 32) & 0x1000f) == 0x10004);
    bench_free(b);
}

/* Page 9: "only updated when CS is high". */
static void a_result_waits_for_cs(void) {
    bench *b = chip(25, 100);
    bench_run(b, 190 * NH_MS);
    CHECK(bits(b, 32) == 0);
    bench_run(b, 210 * NH_MS);
    CHECK(bits(b, 14) == 400);
    bench_volts(b, PIN_TP, OWN + 175 * KELVIN);
    bench_wire(b, PIN_CS, NH_LOW);
    bench_run(b, 330 * NH_MS);
    CHECK(bits(b, 14) == 400);
    CHECK(bits(b, 14) == 800);
    bench_free(b);
}

static void the_driver(void) {
    max31855_result r;
    bench *b = chip(-10.5, -200);
    max31855_init(PIN_CS, PIN_SCK, PIN_SO);
    CHECK(max31855_read(PIN_CS, PIN_SCK, PIN_SO, &r) == HAL_ENACK); /* too early */
    hal_sleep_ms(220);
    CHECK(max31855_read(PIN_CS, PIN_SCK, PIN_SO, &r) == HAL_OK);
    CHECK(r.centi == -20000 && r.own_centi == -1050 && r.fault == 0);
    bench_volts(b, PIN_TP, 3.3);
    hal_sleep_ms(110);
    CHECK(max31855_read(PIN_CS, PIN_SCK, PIN_SO, &r) == HAL_EDATA && r.fault == MAX31855_OPEN);
    bench_power(b, false);
    CHECK(max31855_read(PIN_CS, PIN_SCK, PIN_SO, &r) == HAL_ENACK);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

int main(void) {
    the_tables();
    what_is_wrong_with_the_wires();
    a_result_waits_for_cs();
    the_driver();
    return 0;
}
