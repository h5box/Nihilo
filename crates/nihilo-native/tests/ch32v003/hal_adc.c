/* hal_adc_read() and hal_supply_mv(): every channel, every supply, and the tolerance of the
 * internal reference. */
#include "calls.h"

#include <math.h>
#include <stdio.h>

static void board(double supply, double reference) {
    rig_new(firmware[0]);
    bench_volts(b, PIN_VDD, supply);
    bench_stimulus(b, STIM_REFERENCE, reference);
    bench_power(b, true);
    reaches("main");
    run_for(3 * NH_MS);
}

/* To within a step of the converter, of which the supply has 1024 */
static void reads(int pin, uint32_t channel, double share, double supply) {
    bench_volts(b, pin, share * supply);
    double value = call(CALL_ADC_READ, pin_code(pin), channel, 0, 0) / 65535.0;
    CHECK(fabs(value * 1023 - share * 1024) <= 1.001);
}

static bool sleeps(void) {
    return cpu()->asleep;
}

/* Each line of package.nhl: the pin counts, and no other one. The model has the channels from
 * DS table 2-1. */
TEST(every_channel) {
    char line[256], name[8];
    int channel, lines = 0;
    FILE *f = fopen(package, "r");
    CHECK(f);
    while (fgets(line, sizeof line, f)) {
        if (sscanf(line, " map %7s ADC1 channel %d", name, &channel) != 2)
            continue;
        int pin = pin_named(name);
        board(3.3, 1.2);
        for (int i = 0; i < 20; i++)
            if (i != pin && i != PIN_VDD && i != PIN_VSS)
                bench_volts(b, i, 1.0);
        static const double shares[] = {0, 0.01, 0.25, 0.5, 0.77, 0.999, 1};
        for (int i = 0; i < 7; i++)
            reads(pin, (uint32_t)channel, shares[i], 3.3);
        CHECK(call(CALL_ADC_READ, pin_code(pin), (uint32_t)channel, 0, 0) == 65535);
        bench_volts(b, pin, 0);
        CHECK(call(CALL_ADC_READ, pin_code(pin), (uint32_t)channel, 0, 0) == 0);
        rig_end();
        lines++;
    }
    fclose(f);
    CHECK(lines == 8);
}

/* The reference is somewhere between 1.17 and 1.23 V (DS table 3-5), so the supply comes out up
 * to 2.5 % wrong, and a step of the converter besides. */
TEST(supply) {
    static const double supplies[] = {2.8, 3, 3.3, 3.6, 4.4, 5, 5.5}, references[] = {1.17, 1.2, 1.23};
    for (int s = 0; s < 7; s++)
        for (int r = 0; r < 3; r++) {
            board(supplies[s], references[r]);
            double mv = call(CALL_SUPPLY_MV, 0, 0, 0, 0), step = supplies[s] / references[r] / 1024;
            CHECK(fabs(mv / 1000 / supplies[s] * references[r] / 1.2 - 1) < step + 0.0005);
            CHECK(fabs(mv / 1000 / supplies[s] - 1) < 0.026 + step);
            reads(PIN_PA2, 0, 0.5, supplies[s]);
            CHECK(fabs((double)call(CALL_SUPPLY_MV, 0, 0, 0, 0) - mv) < 1);
            rig_end();
        }
}

/* The converter needs 370 uA (DS table 3-23). It has them only while it works, and that is not
 * for long. The core sleeps meanwhile. */
TEST(short_and_sweet) {
    board(3.3, 1.2);
    CHECK(run_until(sleeps, NH_MS));
    double before = bench_load(b, PIN_VDD);
    bench_volts(b, PIN_PD4, 1.65);
    order(CALL_ADC_READ, pin_code(PIN_PD4), 7, 0, 0);
    nh_time from = reaches("hal_adc_read");
    uint64_t instructions_before = instructions();
    CHECK(run_until(is_done, NH_MS));
    CHECK(bench_now(b) - from < 150 * NH_US);
    CHECK(instructions() - instructions_before < 1500);
    CHECK(run_until(sleeps, NH_MS));
    CHECK_NEAR(bench_load(b, PIN_VDD), before, 1e-9);
}

static void rise(void *arg) {
    (void)arg;
    bench_volts(b, PIN_PD4, 2.64);
}

/* To charge the 8 pF of the pin and the converter to a quarter of a step takes 7 us from a source
 * of 100 kOhm (DS 3.3.14). The pin is looked at for far longer than that. */
TEST(long_sample) {
    board(3.3, 1.2);
    bench_volts(b, PIN_PD4, 0.66);
    order(CALL_ADC_READ, pin_code(PIN_PD4), 7, 0, 0);
    at(reaches("hal_adc_read") + 60 * NH_US, rise, NULL);
    CHECK(run_until(is_done, NH_MS));
    CHECK_NEAR(word_of("result", 0) / 65535.0, 0.8, 0.001);
}

/* It works beside the interrupts of others. */
TEST(among_others) {
    board(3.3, 1.2);
    call(CALL_UART_INIT, pin_code(PIN_PD5), pin_code(PIN_PD6), 115200, 0);
    bench_wire(b, PIN_PD6, NH_HIGH);
    uint8_t bytes[100] = {0}, got[100];
    for (int i = 0; i < 100; i++)
        bytes[i] = (uint8_t)(i * 37);
    line_sends(PIN_PD6, 1e12 / 115200, bytes, 100);
    for (int i = 0; i < 9; i++)
        reads(PIN_PC4, 2, 0.1 * i, 3.3);
    CHECK(run_until(line_is_idle, 20 * NH_MS));
    CHECK(call(CALL_UART_ALL, 0, 0, 0, 0) == 100);
    get_data(got, 100);
    for (int i = 0; i < 100; i++)
        CHECK(got[i] == bytes[i]);
}

/* A pin that was an output before becomes an input. */
TEST(from_output_to_input) {
    board(3.3, 1.2);
    call(CALL_PIN_WRITE, pin_code(PIN_PC4), true, 0, 0);
    call(CALL_PIN_MODE, pin_code(PIN_PC4), 3, 0, 0);
    CHECK(bench_drives(b, PIN_PC4) == NH_HIGH);
    reads(PIN_PC4, 2, 0.3, 3.3);
    CHECK(bench_drives(b, PIN_PC4) == NH_Z && bench_pulls(b, PIN_PC4) == NH_Z);
}

int main(int argc, char **argv) {
    calls_begin(argc, argv);
    CHECK(package);
    for (int lag = 0; lag < 2; lag++) {
        rig_lag(lag);
        RUN(every_channel);
        RUN(supply);
        RUN(short_and_sweet);
        RUN(long_sample);
        RUN(among_others);
        RUN(from_output_to_input);
    }
    puts("ok");
}
