/* The MLX90614 and its driver against the datasheet 3901090614, revision 13. */
#include "bus.h"
#include "mlx90614_drv.h"

#include <math.h>
#include <string.h>

extern const nh_model mlx90614;

static const uint8_t SLEEP[] = {0xff, 0xe8};

static bench *sensor(double surface, double own) {
    bench *b = bench_new(&mlx90614, 4);
    bench_volts(b, PIN_VDD, 3);
    bench_wire(b, PIN_SCL, NH_HIGH);
    bench_wire(b, PIN_SDA, NH_HIGH);
    bench_stimulus(b, STIM_SURFACE, surface);
    bench_stimulus(b, STIM_TEMPERATURE, own);
    bench_stimulus(b, STIM_EMISSIVITY, 1);
    /* It fills the view, as whoever says nothing of its size gets it. */
    bench_stimulus(b, STIM_WIDTH, 10000);
    bench_stimulus(b, STIM_LENGTH, 10000);
    bench_stimulus(b, STIM_DISTANCE, 25);
    bench_stimulus(b, STIM_AROUND, 25);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_power(b, true);
    bus_new(b, PORT_I2C, 0x5a);
    BUS.hertz = 100e3;
    return b;
}
static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static unsigned ask(bench *b, uint8_t command) {
    uint8_t v[3];
    CHECK(bench_i2c_write(b, PORT_I2C, &command, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, v, 3) == 3);
    return v[0] | (unsigned)v[1] << 8 | (unsigned)v[2] << 16;
}
static bool put(bench *b, unsigned command, unsigned value, unsigned pec) {
    uint8_t v[] = {(uint8_t)command, (uint8_t)value, (uint8_t)(value >> 8), (uint8_t)pec};
    return bench_i2c_write(b, PORT_I2C, v, 4, true) == 4;
}

/* Figure 8: 0x3ad2 with the checksum 0x30. The examples of page 30. */
static void the_examples(void) {
    static const struct {
        double celsius;
        unsigned code;
    } TABLE[] = {{-70, 0x27ad}, {-69.98, 0x27ae}, {28.75, 0x3af7}, {28.77, 0x3af8}, {382.19, 0x7fff}};
    bench *b = sensor(0x3ad2 * 0.02 - 273.15, 25);
    wait_ms(b, 249);
    CHECK((ask(b, 7) & 0xffff) == 0 && (ask(b, 0xf0) & 0xffff) == 0);
    wait_ms(b, 2);
    CHECK(ask(b, 7) == 0x303ad2 && (ask(b, 0xf0) & 0xffff) == 0x10);
    CHECK_NEAR(bench_load(b, PIN_VDD), 1.3e-3, 1e-9);
    for (int i = 0; i < 5; i++) {
        bench_stimulus(b, STIM_SURFACE, TABLE[i].celsius);
        wait_ms(b, 101);
        CHECK_NEAR(ask(b, 7) & 0xffff, TABLE[i].code, 1);
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Figure 22, at both sides of a border. */
static void as_wrong_as_allowed(void) {
    static const struct {
        double own, object, kelvin;
    } TABLE[] = {{25, 30, 0.5}, {25, 59, 0.5}, {25, 61, 1},  {-1, 30, 1},
                 {-30, 150, 4}, {60, 350, 4},  {60, 200, 3}, {25, -50, 2}};
    for (int i = 0; i < 8; i++) {
        bench *b = sensor(TABLE[i].object, TABLE[i].own);
        bench_stimulus(b, STIM_DEVIATION, -1);
        wait_ms(b, 251);
        CHECK_NEAR((ask(b, 7) & 0xffff) * 0.02 - 273.15, TABLE[i].object - TABLE[i].kelvin, 0.011);
        CHECK_NEAR((ask(b, 6) & 0xffff) * 0.02 - 273.15, TABLE[i].own, 0.011);
        bench_free(b);
    }
}

/* Figures 9 and 11, page 16 and page 22. */
static void the_eeprom_and_sleep(void) {
    static const uint8_t WRONG[] = {0xff, 0xe9};
    bench *b = sensor(25, 25);
    CHECK((ask(b, 0x24) & 0xffff) == 0xffff && (ask(b, 0x2e) & 0xff) == 0x5a);
    CHECK(put(b, 0x22, 0xc807, 0x48));
    CHECK((ask(b, 0xf0) & 0x80) != 0);
    CHECK(put(b, 0x22, 0xc807, 0x48) && bench_faults(b) == 1); /* the last one still goes on */
    wait_ms(b, 6);
    CHECK((ask(b, 0xf0) & 0x80) == 0 && (ask(b, 0x22) & 0xffff) == 0xc807);
    CHECK(put(b, 0x22, 0xc807, 0x48) && bench_faults(b) == 2); /* not erased */
    CHECK(!put(b, 0x22, 0xc807, 0x49) && strstr(bench_log(b), "wrong checksum") != NULL);
    CHECK(bench_i2c_write(b, PORT_I2C, WRONG, 2, true) == 1);
    CHECK(bench_i2c_write(b, PORT_I2C, SLEEP, 2, true) == 2);
    CHECK_NEAR(bench_load(b, PIN_VDD), 2.5e-6, 1e-9);
    CHECK(bench_i2c_write(b, PORT_I2C, SLEEP, 2, true) < 0);
    bench_wire(b, PIN_SDA, NH_LOW);
    wait_ms(b, 32);
    bench_wire(b, PIN_SDA, NH_HIGH);
    CHECK(bench_load(b, PIN_VDD) < 1e-5);
    bench_wire(b, PIN_SDA, NH_LOW);
    wait_ms(b, 34);
    bench_wire(b, PIN_SDA, NH_HIGH);
    CHECK_NEAR(bench_load(b, PIN_VDD), 1.3e-3, 1e-9);
    bench_free(b);
}

static void the_driver(void) {
    int32_t surface = 7, own = 7;
    for (int clock = 0; clock < 2; clock++) {
        bench *b = sensor(200, 25);
        BUS.fast = clock * 0.05;
        BUS.hurry = clock * 0.99e-3;
        CHECK(mlx90614_read(0, 0x5a, &surface, &own) == HAL_EDATA && surface == 7);
        wait_ms(b, 251);
        CHECK(mlx90614_read(0, 0x5a, &surface, &own) == HAL_OK);
        CHECK_NEAR(surface, 20000, 1);
        CHECK_NEAR(own, 2500, 1);
        /* Oxidized steel, say. The law of Stefan and Boltzmann, worked out apart:
         * (298.15^4 + 0.8 (473.15^4 - 298.15^4))^(1/4) = 451.82 K. */
        bench_stimulus(b, STIM_EMISSIVITY, 0.8);
        wait_ms(b, 101);
        CHECK(mlx90614_read(0, 0x5a, &surface, &own) == HAL_OK);
        CHECK_NEAR(surface, 45182 - 27315, 3);
        CHECK(mlx90614_emissivity(0, 0x5a, 99) == HAL_ERANGE);
        CHECK(mlx90614_emissivity(0, 0x5a, 800) == HAL_OK);
        nh_time now = bench_now(b);
        CHECK(mlx90614_emissivity(0, 0x5a, 800) == HAL_OK && bench_now(b) - now < NH_MS);
        CHECK(bench_i2c_write(b, PORT_I2C, SLEEP, 2, true) == 2);
        bench_wire(b, PIN_SDA, NH_LOW);
        wait_ms(b, 34);
        bench_wire(b, PIN_SDA, NH_HIGH);
        wait_ms(b, 251);
        CHECK(mlx90614_read(0, 0x5a, &surface, &own) == HAL_OK);
        CHECK_NEAR(surface, 20000, 2);
        CHECK(bench_faults(b) == 0);
        surface = own = 7;
        CHECK(mlx90614_read(0, 0x5b, &surface, &own) == HAL_ENACK && surface == 7);
        BUS.answer = (const uint8_t[]){0xd2, 0x3a, 0x31};
        CHECK(mlx90614_read(0, 0x5a, &surface, &own) == HAL_EDATA && surface == 7);
        bench_free(b);
    }
}

int main(void) {
    the_examples();
    as_wrong_as_allowed();
    the_eeprom_and_sleep();
    the_driver();
    return 0;
}
