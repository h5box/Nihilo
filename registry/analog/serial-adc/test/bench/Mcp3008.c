/* MCP3008 against DS21295D: figures 5-1, 5-2 and 6-1, and what pages 3 and 4 forbid. */
#include "bench.h"

#include <string.h>

extern const nh_model serial_adc;

static bench *powered(double supply, double reference) {
    bench *b = bench_new(&serial_adc, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, supply);
    bench_volts(b, PIN_VREF, reference);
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

/* One period of the clock; what DOUT is when it rises, as '0', '1' or 'z'. */
static char clock(bench *b, bool in, nh_time half) {
    bench_wire(b, PIN_DIN, in ? NH_HIGH : NH_LOW);
    later(b, half);
    nh_out out = bench_drives(b, PIN_DOUT);
    bench_wire(b, PIN_CLK, NH_HIGH);
    later(b, half);
    bench_wire(b, PIN_CLK, NH_LOW);
    return out == NH_Z ? 'z' : out == NH_HIGH ? '1' : '0';
}

static void ask(bench *b, const char *in, char *out, nh_time half) {
    bench_wire(b, PIN_CS, NH_LOW);
    size_t n = strlen(in);
    for (size_t i = 0; i < n; i++)
        out[i] = clock(b, in[i] == '1', half);
    out[n] = 0;
    later(b, half);
    bench_wire(b, PIN_CS, NH_HIGH);
    later(b, NH_US);
}

/* 24 bits as in figure 6-1: 1.25 V of 5 V are 0100000000. */
static void answers_as_the_figure_shows(void) {
    bench *b = powered(5, 5);
    char out[64];
    bench_volts(b, PIN_CH3, 1.2501);
    ask(b, "000000011011000000000000", out, 500 * NH_NS);
    CHECK(!strcmp(out, "zzzzzzzzzzzzz00100000000"));
    /* Then once more, the least significant bit first, and zeros. 341 is 0101010101. */
    bench_volts(b, PIN_CH3, 5 * 341.5 / 1024);
    ask(b,
        "11011"
        "00"
        "0000000000"
        "000000000"
        "000",
        out, 500 * NH_NS);
    CHECK(!strcmp(out, "zzzzz"
                       "z0"
                       "0101010101"
                       "010101010"
                       "000"));
    CHECK(bench_drives(b, PIN_DOUT) == NH_Z);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static int value(bench *b, const char *command) {
    char in[18] = "00000000000000000", out[18];
    memcpy(in, command, 5);
    ask(b, in, out, 500 * NH_NS);
    int v = 0;
    for (int i = 7; i < 17; i++)
        v = v << 1 | (out[i] == '1');
    return v;
}

static void every_channel_and_pair(void) {
    static const int pins[] = {PIN_CH0, PIN_CH1, PIN_CH2, PIN_CH3, PIN_CH4, PIN_CH5, PIN_CH6, PIN_CH7};
    bench *b = powered(5, 2.5);
    for (int i = 0; i < 8; i++)
        bench_volts(b, pins[i], 2.5 * (100 * i + 50.5) / 1024);
    for (int i = 0; i < 8; i++) {
        char command[6] = {'1', '1', (char)('0' + (i >> 2)), (char)('0' + (i >> 1 & 1)), (char)('0' + (i & 1)), 0};
        CHECK(value(b, command) == 100 * i + 50);
    }
    bench_volts(b, PIN_CH4, 1);
    bench_volts(b, PIN_CH5, 0.05);
    CHECK(value(b, "10100") == (int)(0.95 / 2.5 * 1024));
    CHECK(bench_faults(b) == 0);
    CHECK(value(b, "10101") == 0);
    CHECK(bench_faults(b) == 1); /* 1 V at the negative input */
    bench_free(b);
}

static void steps_and_ends(void) {
    bench *b = powered(5, 5);
    bench_volts(b, PIN_CH0, 5 * 0.999 / 1024);
    CHECK(value(b, "11000") == 0);
    bench_volts(b, PIN_CH0, 5 * 1.001 / 1024);
    CHECK(value(b, "11000") == 1);
    bench_volts(b, PIN_CH0, 5.2);
    CHECK(value(b, "11000") == 1023);
    bench_stimulus(b, STIM_OFFSET, -1.5);
    bench_volts(b, PIN_CH0, 5 * 512.6 / 1024);
    CHECK(value(b, "11000") == 511);
    bench_volts(b, PIN_CH0, 0);
    CHECK(value(b, "11000") == 0);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* The input counts in the moment when the clock after D0 falls. */
static void samples_once(void) {
    bench *b = powered(5, 5);
    bench_volts(b, PIN_CH0, 2.5);
    bench_wire(b, PIN_CS, NH_LOW);
    for (const char *c = "110000"; *c; c++)
        clock(b, *c == '1', 500 * NH_NS);
    bench_volts(b, PIN_CH0, 0);
    CHECK(clock(b, false, 500 * NH_NS) == '0');
    CHECK(clock(b, false, 500 * NH_NS) == '1');
    bench_free(b);
}

static void bits_come_after_their_delay(void) {
    for (int low = 0; low <= 1; low++) {
        bench *b = powered(low ? 2.7 : 5, low ? 2.7 : 5);
        bench_volts(b, PIN_CH0, 5);
        bench_wire(b, PIN_CS, NH_LOW);
        for (const char *c = "1100000"; *c; c++)
            clock(b, *c == '1', 500 * NH_NS);
        nh_time fell = bench_now(b), delay = (low ? 200 : 125) * NH_NS;
        bench_run(b, fell + delay - 1000);
        CHECK(bench_drives(b, PIN_DOUT) == NH_LOW);
        bench_run(b, fell + delay + 1000);
        CHECK(bench_drives(b, PIN_DOUT) == NH_HIGH);
        bench_free(b);
    }
}

static void refuses_a_clock_that_is_too_fast(void) {
    char out[64];
    bench *b = powered(5, 5);
    ask(b, "11000000000000000", out, 139 * NH_NS); /* 3.6 MHz */
    CHECK(bench_faults(b) == 0);
    ask(b, "11000000000000000", out, 120 * NH_NS);
    CHECK(bench_faults(b) > 0 && strstr(bench_log(b), "CLK runs at 4.17 MHz: at 5.0 V the limit is 3.60 MHz"));
    bench_free(b);
    b = powered(2.7, 2.7);
    ask(b, "11000000000000000", out, 371 * NH_NS); /* 1.35 MHz */
    CHECK(bench_faults(b) == 0);
    ask(b, "11000000000000000", out, 139 * NH_NS);
    CHECK(bench_faults(b) > 0);
    bench_free(b);
}

static void refuses_other_mistakes(void) {
    char out[64];
    bench *b = powered(5, 0);
    ask(b, "11000000000000000", out, 500 * NH_NS);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "VREF"));
    bench_free(b);

    b = powered(5, 5);
    ask(b, "11000000000000000", out, 50 * NH_US); /* 10 kHz: 1.0 ms after the sample */
    CHECK(bench_faults(b) == 0);
    ask(b, "11000000000000000", out, 70 * NH_US);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "1.2 ms"));
    bench_free(b);

    b = powered(5, 5);
    bench_wire(b, PIN_CS, NH_LOW);
    later(b, NH_US);
    bench_wire(b, PIN_CS, NH_HIGH);
    later(b, 200 * NH_NS);
    bench_wire(b, PIN_CS, NH_LOW);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "270 ns"));
    bench_free(b);
}

/* If CS is low when the supply comes, it has to go high once. */
static void waits_for_an_edge_of_its_select_line(void) {
    char out[64];
    bench *b = bench_new(&serial_adc, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    bench_volts(b, PIN_VREF, 5);
    bench_volts(b, PIN_CH0, 5);
    bench_wire(b, PIN_CS, NH_LOW);
    bench_wire(b, PIN_CLK, NH_LOW);
    bench_power(b, true);
    ask(b, "11000000000000000", out, 500 * NH_NS);
    CHECK(!strcmp(out, "zzzzzzzzzzzzzzzzz"));
    ask(b, "11000000000000000", out, 500 * NH_NS);
    CHECK(!strcmp(out, "zzzzzz01111111111"));
    bench_free(b);
}

static void draws_current_while_selected(void) {
    bench *b = powered(5, 5);
    CHECK_NEAR(bench_load(b, PIN_VDD), 5e-9, 1e-12);
    CHECK_NEAR(bench_load(b, PIN_VREF), 0, 1e-12);
    bench_wire(b, PIN_CS, NH_LOW);
    CHECK_NEAR(bench_load(b, PIN_VDD), 425e-6, 1e-9);
    CHECK_NEAR(bench_load(b, PIN_VREF), 100e-6, 1e-9);
    bench_free(b);
}

int main(void) {
    answers_as_the_figure_shows();
    every_channel_and_pair();
    steps_and_ends();
    samples_once();
    bits_come_after_their_delay();
    refuses_a_clock_that_is_too_fast();
    refuses_other_mistakes();
    waits_for_an_edge_of_its_select_line();
    draws_current_while_selected();
    return 0;
}
