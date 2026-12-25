/* MCP3208 against DS21298E: figure 5-1, equation 4-1 and the times of page 3. */
#include "bench.h"

#include <string.h>

extern const nh_model serial_adc;

static bench *powered(double supply) {
    bench *b = bench_new(&serial_adc, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, supply);
    bench_volts(b, PIN_VREF, supply);
    bench_wire(b, PIN_CS, NH_HIGH);
    bench_wire(b, PIN_CLK, NH_LOW);
    bench_wire(b, PIN_DIN, NH_LOW);
    bench_power(b, true);
    bench_run(b, NH_US);
    return b;
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

/* What DOUT is at each rising edge, as '0', '1' or 'z'. */
static void ask(bench *b, const char *in, char *out, nh_time half) {
    bench_wire(b, PIN_CS, NH_LOW);
    size_t n = strlen(in);
    for (size_t i = 0; i < n; i++) {
        bench_wire(b, PIN_DIN, in[i] == '1' ? NH_HIGH : NH_LOW);
        later(b, half);
        nh_out level = bench_drives(b, PIN_DOUT);
        out[i] = level == NH_Z ? 'z' : level == NH_HIGH ? '1' : '0';
        bench_wire(b, PIN_CLK, NH_HIGH);
        later(b, half);
        bench_wire(b, PIN_CLK, NH_LOW);
    }
    out[n] = 0;
    later(b, half);
    bench_wire(b, PIN_CS, NH_HIGH);
}

int main(void) {
    char out[64];
    bench *b = powered(5);
    /* 4096 * 1.6675 V / 5 V = 1366.0: 010101010110, after the null bit, on channel 3. */
    bench_volts(b, PIN_CH3, 5 * 1366.5 / 4096);
    ask(b, "1101100000000000000", out, 250 * NH_NS); /* 2 MHz */
    CHECK(!strcmp(out, "zzzzzz0010101010110"));
    CHECK(bench_faults(b) == 0);
    /* 500 ns of rest are enough, 400 ns are not. */
    later(b, 500 * NH_NS);
    ask(b, "1101100000000000000", out, 250 * NH_NS);
    CHECK(bench_faults(b) == 0);
    later(b, 400 * NH_NS);
    ask(b, "1101100000000000000", out, 250 * NH_NS);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "needs 500 ns"));
    later(b, NH_US);
    /* A clock that an MCP3008 bears. */
    ask(b, "1101100000000000000", out, 150 * NH_NS);
    CHECK(bench_faults(b) > 1 && strstr(bench_log(b), "the limit is 2.00 MHz"));
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.5e-6, 1e-12);
    bench_free(b);

    b = powered(2.7);
    ask(b, "1101100000000000000", out, 500 * NH_NS);
    CHECK(bench_faults(b) == 0);
    later(b, NH_US);
    ask(b, "1101100000000000000", out, 250 * NH_NS);
    CHECK(bench_faults(b) > 0);
    bench_free(b);
    return 0;
}
