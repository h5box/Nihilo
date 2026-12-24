/* The terminal against a UART written here, with a bit time of its own. */
#include "bench.h"

#include <stdlib.h>
#include <string.h>

extern const nh_model terminal;

/* Faster ones come as messages, which the runtime makes of edges: tests/runtime_talk.rs. */
#define BAUD 200
#define FAST 115200
static const double BIT = 1e12 / BAUD; /* picoseconds */

static bench *plugged_in(double baud) {
    bench *b = bench_new(&terminal, 3);
    bench_param(b, PARAM_BAUD, baud);
    bench_param(b, PARAM_VOLTS, 3.3);
    bench_stimulus(b, STIM_CONNECTED, 1);
    bench_wire(b, PIN_RX, NH_HIGH);
    bench_power(b, true);
    bench_run(b, NH_MS);
    return b;
}

/* One frame on the wire, start bit first, with bits `slow` times as long as
 * they should be. Returns at the end of the stop bit. */
static void send_frame(bench *b, unsigned byte, bool stop, double slow) {
    nh_time start = bench_now(b);
    unsigned frame = byte << 1 | (unsigned)stop << 9;
    for (int bit = 0; bit < 10; bit++) {
        bench_wire(b, PIN_RX, frame >> bit & 1 ? NH_HIGH : NH_LOW);
        bench_run(b, start + (nh_time)((bit + 1) * BIT * slow));
    }
}

static void shows_every_byte(void) {
    bench *b = plugged_in(BAUD);
    for (unsigned byte = 1; byte < 256; byte++)
        send_frame(b, byte, true, 1);
    CHECK(strlen(bench_said(b)) == 255);
    for (unsigned byte = 1; byte < 256; byte++)
        CHECK((unsigned char)bench_said(b)[byte - 1] == byte);
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

/* The stop bit is looked at 9.5 bit times after the start. A sender that is
 * slower than 9.5/9 has not begun it by then, one faster than 9.5/10 is through
 * with it. */
static void forgives_a_wrong_clock_up_to_5_percent(void) {
    static const struct {
        double slow;
        bool good;
    } cases[] = {{1.050, true}, {1.060, false}, {0.955, true}, {0.945, false}};
    for (int i = 0; i < 4; i++) {
        bench *b = plugged_in(BAUD);
        send_frame(b, 0x35, true, cases[i].slow);
        send_frame(b, 0x35, true, cases[i].slow); /* begins with a low bit, ends with a low bit */
        CHECK((strcmp(bench_said(b), "55") == 0) == cases[i].good);
        CHECK((strstr(bench_log(b), "framing error 1") == NULL) == cases[i].good);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

static void ignores_a_spike(void) {
    bench *b = plugged_in(BAUD);
    nh_time start = bench_now(b);
    bench_wire(b, PIN_RX, NH_LOW);
    bench_run(b, start + (nh_time)(0.49 * BIT));
    bench_wire(b, PIN_RX, NH_HIGH);
    bench_run(b, start + (nh_time)BIT);
    send_frame(b, 'x', true, 1);
    CHECK(strcmp(bench_said(b), "x") == 0);
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void reports_a_missing_stop_bit(void) {
    bench *b = plugged_in(BAUD);
    send_frame(b, 'a', false, 1);
    bench_wire(b, PIN_RX, NH_HIGH);
    bench_run(b, bench_now(b) + (nh_time)BIT);
    send_frame(b, 'b', true, 1);
    CHECK(strcmp(bench_said(b), "b") == 0);
    CHECK(strstr(bench_log(b), "framing error 1: no stop bit after 0x61 at 200 baud") != NULL);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* A device without power holds the line low for long. */
static void a_break_is_one_note(void) {
    bench *b = plugged_in(BAUD);
    bench_wire(b, PIN_RX, NH_LOW);
    bench_run(b, NH_S);
    bench_wire(b, PIN_RX, NH_HIGH);
    bench_run(b, NH_S + 10 * NH_MS);
    send_frame(b, 'c', true, 1);
    CHECK(strcmp(bench_said(b), "c") == 0);
    CHECK(strstr(bench_log(b), "break") != NULL && strstr(bench_log(b), "error 2") == NULL);
    bench_free(b);
}

/* A device that was set to another speed than the terminal, after a spike as it starts. */
static void names_the_speed_of_the_device(void) {
    static const struct {
        double baud;
        const char *said;
    } cases[] = {{9600, "the device sends 9600 baud, this terminal listens at 115200"},
                 {19200 * 1.03, "the device sends 19200 baud, "},
                 {921600, "the device sends 921600 baud, "},
                 {74880, "the device sends 74880 baud, which is no usual rate, "}};
    for (int i = 0; i < 4; i++) {
        bench *b = plugged_in(BAUD);
        bench_wire(b, PIN_RX, NH_LOW);
        bench_run(b, bench_now(b) + 100 * NH_NS);
        bench_wire(b, PIN_RX, NH_HIGH);
        bench_run(b, bench_now(b) + NH_MS);
        for (int k = 0; k < 20; k++)
            for (const char *c = "Hello, world\n"; *c; c++)
                send_frame(b, (unsigned char)*c, true, BAUD / cases[i].baud);
        CHECK(strstr(bench_log(b), cases[i].said) != NULL);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

static void many_errors_fill_no_log(void) {
    bench *b = plugged_in(BAUD);
    for (int i = 0; i < 1000; i++) {
        send_frame(b, 0x55, false, 1);
        bench_wire(b, PIN_RX, NH_HIGH);
        bench_run(b, bench_now(b) + (nh_time)BIT);
    }
    int lines = 0;
    for (const char *c = bench_log(b); *c; c++)
        lines += *c == '\n';
    CHECK(lines == 10); /* 1, 2, 4 .. 512 */
    bench_free(b);
}

/* Level of the TX line at a time, from its recorded edges. */
static bool tx_level(const bench *b, nh_time t) {
    const bench_edge *e;
    bool level = false;
    for (int i = 0, n = bench_edges(b, &e); i < n && e[i].at <= t; i++)
        if (e[i].pin == PIN_TX)
            level = e[i].high;
    return level;
}

static void types_at_its_baud_rate(double baud) {
    static const char text[] = "Hello, \x01\x7f\x80\xff";
    double bit = 1e12 / baud;
    bench *b = plugged_in(baud);
    CHECK(bench_drives(b, PIN_TX) == NH_HIGH);
    nh_time start = bench_now(b);
    for (const char *c = text; *c; c++)
        bench_console(b, (uint8_t)*c);
    bench_run(b, start + (nh_time)(10 * bit * sizeof text));
    for (int i = 0; text[i]; i++) {
        unsigned frame = (unsigned)(uint8_t)text[i] << 1 | 1u << 9;
        for (int k = 0; k < 10; k++) {
            /* Just inside both ends of every bit, however long the text is. */
            CHECK(tx_level(b, start + (nh_time)((10 * i + k + 0.001) * bit)) == (frame >> k & 1));
            CHECK(tx_level(b, start + (nh_time)((10 * i + k + 0.999) * bit)) == (frame >> k & 1));
        }
    }
    CHECK(bench_drives(b, PIN_TX) == NH_HIGH);
    bench_free(b);
}

/* The byte whose start bit begins at `start`. */
static unsigned typed_byte(const bench *b, nh_time start) {
    unsigned byte = 0;
    CHECK(!tx_level(b, start + (nh_time)(0.5 * BIT)) && tx_level(b, start + (nh_time)(9.5 * BIT)));
    for (int k = 0; k < 8; k++)
        byte |= (unsigned)tx_level(b, start + (nh_time)((k + 1.5) * BIT)) << k;
    return byte;
}

/* More in total than the terminal can hold at a time. */
static void types_a_long_text(void) {
    bench *b = plugged_in(BAUD);
    for (int part = 0; part < 3; part++) {
        nh_time start = bench_now(b);
        for (int i = 0; i < 3000; i++)
            bench_console(b, (uint8_t)(i * 7 + part));
        bench_run(b, start + (nh_time)(30001 * BIT));
        for (int i = 0; i < 3000; i += 250)
            CHECK(typed_byte(b, start + (nh_time)(10 * i * BIT)) == (uint8_t)(i * 7 + part));
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void both_directions_at_once(void) {
    bench *b = plugged_in(BAUD);
    for (int i = 0; i < 20; i++)
        bench_console(b, 0x5a);
    bench_run(b, bench_now(b) + (nh_time)(0.3 * BIT));
    for (int i = 0; i < 20; i++)
        send_frame(b, 'A' + (unsigned)i, true, 1.02);
    CHECK(strcmp(bench_said(b), "ABCDEFGHIJKLMNOPQRST") == 0);
    CHECK(bench_log(b)[0] == 0);
    const bench_edge *e;
    int falls = 0;
    for (int i = 0, n = bench_edges(b, &e); i < n; i++)
        falls += e[i].pin == PIN_TX && !e[i].high;
    CHECK(falls == 20 * 4); /* 0x5a: start bit, then 0 1 0 1 1 0 1 0 */
    bench_free(b);
}

static void unplugged_it_is_not_there(void) {
    bench *b = plugged_in(BAUD);
    bench_console(b, 'x');
    bench_run(b, bench_now(b) + (nh_time)(2.5 * BIT));
    bench_stimulus(b, STIM_CONNECTED, 0);
    CHECK(bench_drives(b, PIN_TX) == NH_Z);
    send_frame(b, 'y', true, 1);
    CHECK(bench_said(b)[0] == 0 && bench_drives(b, PIN_TX) == NH_Z);
    bench_console(b, 'z');
    CHECK(strstr(bench_log(b), "0x7a typed into a terminal that is not plugged in") != NULL);
    /* Half a byte from before is forgotten. */
    bench_stimulus(b, STIM_CONNECTED, 1);
    CHECK(bench_drives(b, PIN_TX) == NH_HIGH);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_drives(b, PIN_TX) == NH_HIGH);
    send_frame(b, 'w', true, 1);
    CHECK(strcmp(bench_said(b), "w") == 0 && bench_faults(b) == 0);
    nh_time start = bench_now(b);
    bench_console(b, 'n');
    bench_run(b, start + (nh_time)(10 * BIT));
    CHECK(typed_byte(b, start) == 'n');
    bench_free(b);
}

/* Unplugged in the middle of a byte that arrives: nothing of it is shown. */
static void unplugged_while_receiving(void) {
    bench *b = plugged_in(BAUD);
    bench_wire(b, PIN_RX, NH_LOW);
    bench_run(b, bench_now(b) + (nh_time)(3 * BIT));
    bench_stimulus(b, STIM_CONNECTED, 0);
    bench_stimulus(b, STIM_CONNECTED, 1);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_said(b)[0] == 0 && bench_log(b)[0] == 0);
    bench_free(b);
}

/* Opposite a chip whose characters are messages */
static void speaks_in_messages(void) {
    bench *b = plugged_in(FAST);
    CHECK(bench_listens(b, PORT_UART)->bit_ps == 8680556 && bench_listens(b, PORT_UART)->bits == 8);
    nh_msg m = {.bit_ps = 8680556, .bits = 8, .length = 1, .data = {'k'}};
    bench_tell(b, PORT_UART, &m);
    CHECK(strcmp(bench_said(b), "k") == 0);
    m.flags = NH_BAD;
    bench_tell(b, PORT_UART, &m);
    CHECK(strcmp(bench_said(b), "k") == 0);
    CHECK(strstr(bench_log(b), "framing error 1: no stop bit after 0x6b") != NULL);

    bench_console(b, 'a'); /* nobody hears messages yet */
    CHECK(!bench_sending(b, PORT_UART) && bench_drives(b, PIN_TX) == NH_LOW);
    bench_hearing(b, PORT_UART, true);
    bench_console(b, 'b');
    bench_console(b, 'c');
    bench_run(b, bench_now(b) + (nh_time)(11 * 1e12 / FAST));
    CHECK(bench_sending(b, PORT_UART)->data[0] == 'b' && bench_drives(b, PIN_TX) == NH_HIGH);
    bench_over(b, PORT_UART, true);
    CHECK(bench_sending(b, PORT_UART)->data[0] == 'c');

    /* The plug is pulled while `c` is on the wire, and what is typed then waits for its end. */
    bench_stimulus(b, STIM_CONNECTED, 0);
    CHECK(bench_listens(b, PORT_UART) == NULL);
    bench_stimulus(b, STIM_CONNECTED, 1);
    bench_console(b, 'd');
    CHECK(bench_sending(b, PORT_UART)->data[0] == 'c');
    bench_over(b, PORT_UART, true);
    CHECK(bench_sending(b, PORT_UART)->data[0] == 'd');
    bench_over(b, PORT_UART, true);
    CHECK(!bench_sending(b, PORT_UART) && bench_faults(b) == 0);
    bench_free(b);
}

static void starts_unplugged(void) {
    bench *b = bench_new(&terminal, 3);
    bench_param(b, PARAM_BAUD, BAUD);
    bench_stimulus(b, STIM_CONNECTED, 0);
    bench_power(b, true);
    CHECK(bench_drives(b, PIN_TX) == NH_Z);
    bench_stimulus(b, STIM_CONNECTED, 1);
    CHECK(bench_drives(b, PIN_TX) == NH_HIGH);
    bench_free(b);
}

static void says_when_too_much_is_typed(void) {
    bench *b = plugged_in(BAUD);
    for (int i = 0; i < 4096; i++)
        bench_console(b, 'u');
    CHECK(bench_faults(b) == 0);
    bench_console(b, 'v');
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "0x76 is lost") != NULL);
    /* Room for one more after one has left. */
    bench_run(b, bench_now(b) + (nh_time)(10.5 * BIT));
    bench_console(b, 'w');
    CHECK(bench_faults(b) == 1);
    bench_free(b);
}

static void refuses_an_impossible_baud_rate(void) {
    static const double bad[] = {0, -9600, 49, 12.1e6, 1e300};
    for (int i = 0; i < 5; i++) {
        bench *b = plugged_in(bad[i]);
        CHECK(bench_faults(b) == 1 && bench_drives(b, PIN_TX) == NH_Z);
        bench_stimulus(b, STIM_CONNECTED, 0);
        bench_stimulus(b, STIM_CONNECTED, 1);
        bench_console(b, 'x');
        bench_run(b, NH_S);
        CHECK(bench_drives(b, PIN_TX) == NH_Z);
        bench_free(b);
    }
}

int main(void) {
    shows_every_byte();
    forgives_a_wrong_clock_up_to_5_percent();
    ignores_a_spike();
    reports_a_missing_stop_bit();
    a_break_is_one_note();
    names_the_speed_of_the_device();
    many_errors_fill_no_log();
    types_at_its_baud_rate(BAUD);
    types_at_its_baud_rate(FAST);
    types_at_its_baud_rate(50);
    types_at_its_baud_rate(3e6);
    types_a_long_text();
    both_directions_at_once();
    unplugged_it_is_not_there();
    unplugged_while_receiving();
    speaks_in_messages();
    starts_unplugged();
    says_when_too_much_is_typed();
    refuses_an_impossible_baud_rate();
    return 0;
}
