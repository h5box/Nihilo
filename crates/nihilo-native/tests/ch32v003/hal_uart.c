/* hal_uart_*() against a peer whose clock is right while the chip's is not. */
#include "calls.h"

#include <stdio.h>
#include <string.h>

enum { TX = PIN_PD5, RX = PIN_PD6, BUFFER = 128 };

/* The length of a bit in picoseconds */
static double bit_at(double baud) {
    return 1e12 / baud;
}

static double clock_error;
static uint32_t tx, rx;

static void board_at(const char *elf, int tx_pin, int rx_pin, uint32_t baud) {
    rig_new(elf);
    bench_stimulus(b, STIM_CLOCK_ERROR, clock_error);
    bench_pull_up(b, tx_pin); /* the peer sees no start bit before the chip is ready */
    bench_wire(b, rx_pin, NH_HIGH);
    bench_power(b, true);
    reaches("main");
    run_for(3 * NH_MS);
    tx = pin_code(tx_pin);
    rx = pin_code(rx_pin);
    call(CALL_UART_INIT, tx, rx, baud, 0);
}
static void board(uint32_t baud) {
    board_at(firmware[0], TX, RX, baud);
}

static void write_bytes(const void *bytes, int n) {
    put_data(bytes, n);
    call(CALL_UART_WRITE, tx, rx, (uint32_t)n, 0);
}

/* The peer has heard exactly this since `from`. */
static void heard(int pin, nh_time from, double bit, double error, const void *want, int n) {
    int bytes[1024];
    CHECK(line_heard(pin, from, bit, error, bytes, 1024) == n);
    for (int i = 0; i < n; i++)
        CHECK(bytes[i] == ((const uint8_t *)want)[i]);
}

/* hal_uart_get() gives exactly this. */
static void got(const void *want, int n) {
    uint8_t bytes[DATA];
    CHECK(call(CALL_UART_ALL, tx, rx, 0, 0) == (uint32_t)n);
    get_data(bytes, n);
    CHECK(!memcmp(bytes, want, (size_t)n));
}

static void noise(uint8_t *bytes, int n, uint32_t seed) {
    for (int i = 0; i < n; i++)
        bytes[i] = (uint8_t)random_below(&seed, 256);
}

/* A frame is ten bits long, so that an error of 2.2 % moves its end by 0.22 bits. */
TEST(rates) {
    static const uint32_t rates[] = {750, 1200, 9600, 38400, 57600, 115200, 230400, 460800, 921600, 1500000, 3000000};
    for (unsigned i = 0; i < sizeof rates / sizeof *rates; i++)
        for (int e = -1; e <= 1; e++) {
            clock_error = 0.022 * e;
            board(rates[i]);
            uint8_t bytes[20];
            noise(bytes, 20, i + 1);
            int n = rates[i] < 9600 ? 4 : 20;
            nh_time from = bench_now(b);
            write_bytes(bytes, n);
            run_for((nh_time)(25 * bit_at(rates[i])));
            heard(TX, from, bit_at(rates[i]), e ? 0.24 : 0.02, bytes, n);
            noise(bytes, 20, i + 100);
            line_sends(RX, bit_at(rates[i]), bytes, n);
            CHECK(run_until(line_is_idle, 100 * NH_MS));
            got(bytes, n);
        }
    clock_error = 0;
}

/* The peer would take a short low for a byte. */
TEST(the_line_stays_high) {
    board(9600);
    run_for(5 * NH_MS);
    CHECK(edges_of(TX, 0, NH_NEVER) == 1); /* power-on */
    call(CALL_UART_INIT, tx, rx, 115200, 0);
    run_for(5 * NH_MS);
    CHECK(edges_of(TX, 0, NH_NEVER) == 1 && bench_drives(b, TX) == NH_HIGH);
    CHECK(bench_pulls(b, RX) == NH_HIGH); /* and it does not float while no peer is there */
}

TEST(both_ways_at_once) {
    board(115200);
    uint8_t out[120], in[120];
    noise(out, 120, 1);
    noise(in, 120, 2);
    nh_time from = bench_now(b);
    line_sends(RX, bit_at(115200), in, 120);
    write_bytes(out, 120);
    CHECK(run_until(line_is_idle, 20 * NH_MS));
    run_for(NH_MS);
    heard(TX, from, bit_at(115200), 0.02, out, 120);
    got(in, 120);
}

/* Without a pause between the bytes, and the core sleeps nevertheless. */
TEST(sending_is_quick_and_quiet) {
    static const uint32_t rates[] = {9600, 115200};
    for (int i = 0; i < 2; i++) {
        board(rates[i]);
        uint8_t bytes[100];
        memset(bytes, 0x55, 100); /* an edge at every bit */
        nh_time from = bench_now(b);
        uint64_t before = instructions();
        write_bytes(bytes, 100);
        run_for((nh_time)(20 * bit_at(rates[i])));
        nh_time first = edge_of(TX, false, from, 0), last = edge_of(TX, true, from, 499);
        CHECK_TIME(last - first, 999 * bit_at(rates[i]), bit_at(rates[i]));
        CHECK(instructions() - before < 48000000 / rates[i] * 1000 / (i ? 3 : 20));
    }
}

/* 127 bytes wait, the 128th and all after it are lost, documented in hal_mcu.h. */
TEST(overflow) {
    board(115200);
    uint8_t bytes[200];
    noise(bytes, 200, 3);
    line_sends(RX, bit_at(115200), bytes, BUFFER - 1);
    CHECK(run_until(line_is_idle, 100 * NH_MS));
    got(bytes, BUFFER - 1);
    line_sends(RX, bit_at(115200), bytes, 200);
    CHECK(run_until(line_is_idle, 100 * NH_MS));
    got(bytes, BUFFER - 1);
    line_sends(RX, bit_at(115200), bytes, 50); /* and it goes on as before, around the end of the buffer */
    CHECK(run_until(line_is_idle, 100 * NH_MS));
    got(bytes, 50);
    CHECK((int32_t)call(CALL_UART_GET, tx, rx, 0, 0) == -1);
}

static void line_at(int pin, bool high) {
    bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
}

/* A peer that is switched off or restarted: the line is low for a while, or the stop bit is
 * missing. Nothing of it arrives, and the next bytes do. */
TEST(broken_frames) {
    board(9600);
    static const double lengths[] = {10, 10.5, 25, 200};
    for (int i = 0; i < 4; i++) {
        line_at(RX, false);
        run_for((nh_time)(lengths[i] * bit_at(9600)));
        line_at(RX, true);
        run_for((nh_time)(12 * bit_at(9600)));
        CHECK((int32_t)call(CALL_UART_GET, tx, rx, 0, 0) == -1);
        line_sends(RX, bit_at(9600), "again", 5);
        CHECK(run_until(line_is_idle, 100 * NH_MS));
        got("again", 5);
    }
}

/* Bytes that come while interrupts are off for too long are lost, and no more than those. */
TEST(overrun) {
    board(115200);
    uint8_t bytes[60], all[DATA];
    for (int i = 0; i < 60; i++)
        bytes[i] = (uint8_t)i;
    order(CALL_INTERRUPTS, 2000, 0, 0, 0);
    reaches("masked");
    line_sends(RX, bit_at(115200), bytes, 60);
    CHECK(run_until(line_is_idle, 100 * NH_MS));
    CHECK(run_until(is_done, 100 * NH_MS));
    int n = (int)call(CALL_UART_ALL, tx, rx, 0, 0);
    get_data(all, n);
    CHECK(n > 36 && n < 40 && all[0] == 0); /* 5.2 ms of bytes, 2 ms of them without interrupts */
    int gaps = 0;
    for (int i = 1; i < n; i++)
        gaps += all[i] != all[i - 1] + 1;
    CHECK(gaps == 1 && all[n - 1] == 59);
}

static void send_two(void *arg) {
    (void)arg;
    line_sends(RX, bit_at(115200), "\x11\x22", 2);
}

/* The second byte ends at any cycle about the start of the handler for the first, also
 * between its two reads. The overrun is then left without a byte (RM 12.10.1, ORE), and
 * would call the handler for ever. */
TEST(overrun_at_any_cycle) {
    board(115200);
    int lost = 0;
    for (int cycle = 0; cycle < 400; cycle++) {
        order(CALL_INTERRUPTS, 200, 0, 0, 0);
        at(reaches("masked") + 34 * NH_US + (nh_time)(cycle * bit_at(48e6)), send_two, NULL);
        CHECK(run_until(is_done, 10 * NH_MS));
        uint64_t before = instructions();
        run_for(NH_MS);
        CHECK(line_is_idle() && instructions() - before < 1000);
        int n = (int)call(CALL_UART_ALL, tx, rx, 0, 0);
        CHECK(n == 1 || n == 2);
        CHECK((word_of("data", 0) & 0xff) == 0x11);
        lost += n == 1;
    }
    CHECK(lost > 20 && lost < 380);
}

/* What has been written at the old rate goes out at the old rate. */
TEST(change_of_rate) {
    board(9600);
    nh_time from = bench_now(b);
    write_bytes("slow", 4);
    call(CALL_UART_INIT, tx, rx, 115200, 0);
    nh_time then = bench_now(b);
    write_bytes("quick", 5);
    run_for(NH_MS);
    heard(TX, then, bit_at(115200), 0.02, "quick", 5);
    CHECK_TIME(edge_of(TX, false, then, 0) - edge_of(TX, false, from, 0), 40 * bit_at(9600), NH_NEVER);
    int bytes[8];
    CHECK(line_heard(TX, from, bit_at(9600), 9, bytes, 8) >= 4); /* the quick ones are no frames for it */
    CHECK(bytes[0] == 's' && bytes[1] == 'l' && bytes[2] == 'o' && bytes[3] == 'w');
}

TEST(text) {
    board(115200);
    nh_time from = bench_now(b);
    put_data("T=21.5 H=40.0\n", 15);
    call(CALL_UART_PUTS, tx, rx, 0, 0);
    write_bytes("", 0);
    put_data("", 1);
    call(CALL_UART_PUTS, tx, rx, 0, 0);
    run_for(2 * NH_MS);
    heard(TX, from, bit_at(115200), 0.02, "T=21.5 H=40.0\n", 14);
}

/* RM table 7-10, as BOARD_REMAP_USART1 has it */
TEST(remapped) {
    static const int pins[2][2] = {{PIN_PD6, PIN_PD5}, {PIN_PC0, PIN_PC1}};
    for (int i = 0; i < 2; i++) {
        board_at(firmware[1 + i], pins[i][0], pins[i][1], 115200);
        nh_time from = bench_now(b);
        write_bytes("out", 3);
        run_for(NH_MS);
        heard(pins[i][0], from, bit_at(115200), 0.02, "out", 3);
        line_sends(pins[i][1], bit_at(115200), "in", 2);
        CHECK(run_until(line_is_idle, 100 * NH_MS));
        got("in", 2);
        rig_end();
    }
}

int main(int argc, char **argv) {
    calls_begin(argc, argv);
    CHECK(firmware[2]);
    for (int lag = 0; lag < 2; lag++) {
        rig_lag(lag);
        RUN(rates);
        RUN(the_line_stays_high);
        RUN(both_ways_at_once);
        RUN(sending_is_quick_and_quiet);
        RUN(overflow);
        RUN(broken_frames);
        RUN(overrun);
        RUN(overrun_at_any_cycle);
        RUN(change_of_rate);
        RUN(text);
    }
    RUN(remapped);
    puts("ok");
}
