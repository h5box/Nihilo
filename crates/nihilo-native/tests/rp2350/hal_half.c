/* hal_half.c - the ports of hal_half.h against what the header promises. */
#include "program.h"

#include "hal_half.h"

#include <math.h>
#include <string.h>

/* A bit of the line after another, by a peer with its own clock */
static nh_time put_levels(int pin, uint32_t levels, int count, double bit) {
    nh_time from = bench_now(b);
    for (int i = 0; i < count; i++) {
        bench_wire(b, pin, levels >> i & 1 ? NH_HIGH : NH_LOW);
        program_runs_to(from + (nh_time)((i + 1) * bit));
    }
    return from;
}
static void peer_says(int pin, const char *text, size_t n, double bit) {
    for (size_t i = 0; i < n; i++)
        put_levels(pin, (uint32_t)(uint8_t)text[i] << 1 | 1 << 9, 10, bit);
}

/* What a peer reads from the edges of a line after `from`, up to `most` characters */
static size_t peer_reads(int pin, nh_time from, double bit, char *to, size_t most) {
    const bench_edge *list;
    int edges = bench_edges(b, &list), k = 0;
    size_t n = 0;
    bool level = true;
    for (double t = (double)from; n < most; n++) {
        for (; k < edges && (list[k].pin != pin || (double)list[k].at < t - 0.1 * bit || list[k].high); k++)
            level = list[k].pin == pin ? list[k].high : level;
        if (k == edges)
            break;
        double start = (double)list[k].at;
        uint32_t word = 0;
        for (int i = 0; i < 10; i++) {
            for (; k < edges && (double)list[k].at <= start + (i + 0.5) * bit; k++)
                level = list[k].pin == pin ? list[k].high : level;
            word |= (uint32_t)level << i;
        }
        CHECK((word & 0x201) == 0x200);
        to[n] = (char)(word >> 1);
        t = start + 9.6 * bit;
    }
    return n;
}

/* One wire: the chip does not hear itself, lets go at once, and hears the answer. */
static void wire_at(uint32_t baud, double error) {
    program_start();
    static const hal_half wire = HAL_HALF(GPIO9, PIO1_A);
    double bit = 1e12 / baud;
    bench_pull_up(b, PIN_GPIO9);
    CHECK(hal_half_init(wire, baud, HAL_NO_PIN) == HAL_OK);
    program_runs(20 * NH_US);
    CHECK(bench_drives(b, PIN_GPIO9) == NH_Z);
    nh_time from = bench_now(b);
    hal_half_write(wire, "ping, sixteen of", 16);
    CHECK((double)(bench_now(b) - from) >= 160 * bit);
    CHECK((double)(bench_now(b) - from) < 163 * bit);
    CHECK(bench_drives(b, PIN_GPIO9) == NH_Z);
    char got[20] = {0};
    CHECK(peer_reads(PIN_GPIO9, from, bit, got, 20) == 16 && !strcmp(got, "ping, sixteen of"));
    peer_says(PIN_GPIO9, "pong, and more than ten", 23, bit * (1 + error));
    bench_wire(b, PIN_GPIO9, NH_Z);
    program_runs(NH_US);
    for (int i = 0; i < 23; i++)
        CHECK(hal_half_get(wire) == "pong, and more than ten"[i]);
    CHECK(hal_half_get(wire) == -1);
}
TEST(one_wire) {
    wire_at(1000000, 0);
    wire_at(1000000, 0.035);
    wire_at(1000000, -0.035);
    wire_at(9600, 0.03);
    wire_at(3000000, -0.02);
}

/* The port keeps the line while it sends, and in no gap between two bytes does it fall. */
TEST(two_wires) {
    program_start();
    static const hal_half left = HAL_HALF(GPIO2, PIO1_A), right = HAL_HALF(GPIO28, PIO1_B);
    bench_pull_up(b, PIN_GPIO2);
    bench_pull_up(b, PIN_GPIO28);
    CHECK(hal_half_init(left, 1000000, HAL_NO_PIN) == HAL_OK);
    CHECK(hal_half_init(right, 57600, HAL_NO_PIN) == HAL_OK);
    peer_says(PIN_GPIO28, "early", 5, 1e12 / 57600);
    bench_wire(b, PIN_GPIO28, NH_Z);
    nh_time from = bench_now(b);
    hal_half_write(left, "left", 4);
    hal_half_write(right, "right", 5);
    char got[8] = {0};
    CHECK(peer_reads(PIN_GPIO2, from, 1e6, got, 8) == 4 && !strcmp(got, "left"));
    memset(got, 0, sizeof got);
    CHECK(peer_reads(PIN_GPIO28, from, 1e12 / 57600, got, 8) == 5 && !strcmp(got, "right"));
    /* One that starts anew has no influence on the other. */
    CHECK(hal_half_init(left, 500000, HAL_NO_PIN) == HAL_OK);
    for (int i = 0; i < 5; i++)
        CHECK(hal_half_get(right) == "early"[i]);
    CHECK(hal_half_get(left) == -1 && hal_half_get(right) == -1);
    peer_says(PIN_GPIO2, "x", 1, 2e6);
    CHECK(hal_half_get(left) == 'x');
}

/* A byte without its stop bit, a line that is held low, a spike */
TEST(broken_bytes) {
    program_start();
    static const hal_half wire = HAL_HALF(GPIO9, PIO1_B);
    bench_wire(b, PIN_GPIO9, NH_HIGH);
    CHECK(hal_half_init(wire, 1000000, HAL_NO_PIN) == HAL_OK);
    program_runs(5 * NH_US);
    put_levels(PIN_GPIO9, 0x55 << 1, 10, 1e6);
    put_levels(PIN_GPIO9, 3, 2, 1e6);
    put_levels(PIN_GPIO9, 1, 2, 20e6);
    put_levels(PIN_GPIO9, 3, 2, 1e6);
    put_levels(PIN_GPIO9, 6, 3, 0.2e6);
    put_levels(PIN_GPIO9, 3, 2, 1e6);
    peer_says(PIN_GPIO9, "k", 1, 1e6);
    CHECK(hal_half_get(wire) == 'k' && hal_half_get(wire) == -1);
    CHECK(hal_half_damaged(wire) == 2); /* the spike is none */
}

/* All bytes there are with either parity and one or two stop bits, both ways, and none that says otherwise */
TEST(frames) {
    program_start();
    static const hal_half wire = HAL_HALF(GPIO9, PIO1_B), other = HAL_HALF(GPIO2, PIO1_A);
    CHECK(hal_half_format(wire, 'E', 1) == HAL_ERANGE);
    bench_pull_up(b, PIN_GPIO9);
    bench_pull_up(b, PIN_GPIO2);
    CHECK(hal_half_init(wire, 1000000, HAL_NO_PIN) == HAL_OK);
    CHECK(hal_half_init(other, 1000000, HAL_NO_PIN) == HAL_OK);
    CHECK(hal_half_format(wire, 'e', 1) == HAL_ERANGE && hal_half_format(wire, 'E', 0) == HAL_ERANGE);
    CHECK(hal_half_format(wire, 'E', 3) == HAL_ERANGE);
    uint32_t damaged = 0;
    for (int kind = 0; kind < 4; kind++) {
        int odd = kind & 1, stops = 1 + kind / 2;
        put_levels(PIN_GPIO9, 'o' << 1 | 1 << 9, 10, 1e6); /* before it changes */
        bench_wire(b, PIN_GPIO9, NH_Z);
        CHECK(hal_half_format(wire, odd ? 'O' : 'E', stops) == HAL_OK);
        if (kind == 0)
            CHECK(hal_half_get(wire) == 'o');
        else
            hal_half_get(wire);
        damaged = hal_half_damaged(wire);
        for (int byte = kind; byte < 256; byte += 5) {
            uint8_t out = (uint8_t)byte;
            uint32_t parity = (uint32_t)(__builtin_popcount(out) + odd) & 1;
            nh_time from = bench_now(b);
            hal_half_write(wire, &(uint8_t[]){out, out}, 2);
            const bench_edge *list;
            int n = bench_edges(b, &list), falls = 0;
            nh_time first = 0;
            for (int i = 0; i < n && !first; i++)
                if (list[i].pin == PIN_GPIO9 && !list[i].high && list[i].at >= from)
                    first = list[i].at;
            uint32_t frame = (uint32_t)out << 1 | parity << 9 | 3u << 10;
            for (int bit = 0; bit < 10 + stops; bit++) {
                bool level = true;
                for (int i = 0; i < n && (double)list[i].at <= (double)first + (bit + 0.5) * 1e6; i++)
                    if (list[i].pin == PIN_GPIO9)
                        level = list[i].high;
                CHECK(level == (frame >> bit & 1));
            }
            /* The second one begins when the stop bits are over. */
            for (int i = 0; i < n; i++)
                if (list[i].pin == PIN_GPIO9 && !list[i].high &&
                    fabs((double)(list[i].at - first) - (10 + stops) * 1e6) < 0.2e6)
                    falls++;
            CHECK(falls == 1);
            put_levels(PIN_GPIO9, frame, 10 + stops, 1.02e6);
            CHECK(hal_half_get(wire) == byte && hal_half_get(wire) == -1);
            CHECK(hal_half_damaged(wire) == damaged);
            put_levels(PIN_GPIO9, frame ^ 1u << 9, 10 + stops, 1e6);
            CHECK(hal_half_get(wire) == -1 && hal_half_damaged(wire) == ++damaged);
            bench_wire(b, PIN_GPIO9, NH_Z);
        }
    }
    /* The other port keeps its own frame. */
    peer_says(PIN_GPIO2, "plain", 5, 1e6);
    for (int i = 0; i < 5; i++)
        CHECK(hal_half_get(other) == "plain"[i]);
    CHECK(hal_half_init(wire, 1000000, HAL_NO_PIN) == HAL_OK && !hal_half_damaged(wire));
    peer_says(PIN_GPIO9, "k", 1, 1e6);
    CHECK(hal_half_get(wire) == 'k');
}

/* HAL_UART_BUFFER bytes wait. */
TEST(buffer) {
    program_start();
    static const hal_half wire = HAL_HALF(GPIO9, PIO1_A);
    bench_wire(b, PIN_GPIO9, NH_HIGH);
    CHECK(hal_half_init(wire, 1000000, HAL_NO_PIN) == HAL_OK);
    for (uint32_t i = 0; i < HAL_UART_BUFFER + 10; i++)
        put_levels(PIN_GPIO9, (i & 0xff) << 1 | 1 << 9, 10, 1e6);
    for (uint32_t i = 0; i < HAL_UART_BUFFER; i++)
        CHECK(hal_half_get(wire) == (int)(i & 0xff));
    CHECK(hal_half_get(wire) == -1);
}

/* A transceiver with a direction pin, whose receiver hears what is sent */
static void echo(int pin, bool high) {
    if (pin == PIN_GPIO4)
        bench_wire(b, PIN_GPIO5, high ? NH_HIGH : NH_LOW);
}
TEST(direction) {
    program_start();
    static const hal_half bus = HAL_HALF_OF(HAL_UART(GPIO4, GPIO5, UART1));
    bench_wire(b, PIN_GPIO5, NH_HIGH);
    CHECK(hal_half_init(bus, 500000, HAL_PIN(GPIO3)) == HAL_OK);
    program_runs(50 * NH_US);
    CHECK(bench_drives(b, PIN_GPIO3) == NH_LOW);
    watch(echo);
    nh_time from = bench_now(b);
    hal_half_write(bus, "abc", 3);
    const bench_edge *list;
    int n = bench_edges(b, &list);
    double up = 0, down = 0;
    for (int i = 0; i < n; i++)
        if (list[i].pin == PIN_GPIO3 && list[i].at >= from)
            *(list[i].high ? &up : &down) = (double)list[i].at;
    CHECK(up && down - up > 60e6 && down - up < 62e6);
    CHECK(bench_drives(b, PIN_GPIO3) == NH_LOW);
    peer_says(PIN_GPIO5, "x", 1, 2e6);
    program_runs(100 * NH_US);
    CHECK(hal_half_get(bus) == 'x' && hal_half_get(bus) == -1);
}

TEST(rates) {
    program_start();
    static const hal_half wire = HAL_HALF(GPIO9, PIO1_A), bus = HAL_HALF_OF(HAL_UART(GPIO4, GPIO5, UART1));
    static const uint32_t bad[] = {0, 100, 20000000, 0xffffffff};
    for (int i = 0; i < 4; i++) {
        CHECK(hal_half_init(wire, bad[i], HAL_NO_PIN) == HAL_ERANGE);
        CHECK(hal_half_init(bus, bad[i], HAL_NO_PIN) == HAL_ERANGE);
    }
    CHECK(hal_half_init(wire, 300, HAL_NO_PIN) == HAL_OK);
    CHECK(hal_half_init(bus, 300, HAL_NO_PIN) == HAL_OK);
}

int main(void) {
    RUN(one_wire);
    RUN(two_wires);
    RUN(broken_bytes);
    RUN(frames);
    RUN(buffer);
    RUN(direction);
    RUN(rates);
    return verdict();
}
