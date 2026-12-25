/* MLX90614ESF-BCC: what a bar of 130 C looks like among things of 25 C, seen from 25 mm. The numbers come from 400,000
 * rays sent out at random under the angles of figure 30, not from the sums of the model. */
#include "bench.h"

extern const nh_model mlx90614;

static double told(bench *b) {
    uint8_t object = 7, in[3] = {0, 0, 0};
    bench_run(b, bench_now(b) + 200 * NH_MS);
    CHECK(bench_i2c_write(b, PORT_I2C, &object, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 3) == 3);
    return (in[0] | in[1] << 8) * 0.02 - 273.15;
}

int main(void) {
    static const double MM[][2] = {{40, 80}, {20, 20}, {10, 10}}, CELSIUS[] = {124.47, 114.21, 77.23};
    bench *b = bench_new(&mlx90614, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 3);
    bench_power(b, true);
    bench_run(b, 300 * NH_MS);
    bench_stimulus(b, STIM_SURFACE, 130);
    /* All of the view is the bar. */
    CHECK_NEAR(told(b), 130, 0.05);
    for (int i = 0; i < 3; i++) {
        bench_stimulus(b, STIM_WIDTH, MM[i][0]);
        bench_stimulus(b, STIM_LENGTH, MM[i][1]);
        CHECK_NEAR(told(b), CELSIUS[i], 0.4);
    }
    /* What is around it as warm as itself: its size is nothing to it. */
    bench_stimulus(b, STIM_AROUND, 130);
    CHECK_NEAR(told(b), 130, 0.05);
    bench_free(b);
    return 0;
}
