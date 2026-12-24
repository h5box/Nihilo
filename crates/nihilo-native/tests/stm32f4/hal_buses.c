/* The ports of hal_spi.h and hal_can.h against what the headers promise */
#include "program.h"

#include "hal_can.h"
#include "hal_half.h"
#include "hal_spi.h"

#include <math.h>
#include <string.h>

/* ------------------------------------------------------ one line for both */

static void peer_says(int pin, const char *text, double bit) {
    for (; *text; text++)
        for (int i = 0; i < 10; i++) {
            bench_wire(b, pin, ((uint32_t)(uint8_t)*text << 1 | 1 << 9) >> i & 1 ? NH_HIGH : NH_LOW);
            program_runs((nh_time)bit);
        }
}

/* The chip does not hear itself, lets go at once, and hears the answer that follows at once. */
static void half_wire(void) {
    static const hal_half wires[] = {HAL_HALF(PA9, USART1), HAL_HALF(PB10, USART3)};
    static const int pins[] = {PIN_PA9, PIN_PB10};
    for (int k = 0; k < 2; k++) {
        program_start();
        bench_pull_up(b, pins[k]);
        CHECK(hal_half_init(wires[k], 1000000, HAL_NO_PIN) == HAL_OK);
        program_runs(20 * NH_US);
        CHECK(bench_drives(b, pins[k]) == NH_Z);
        for (int again = 0; again < 2; again++) {
            nh_time from = bench_now(b);
            hal_half_write(wires[k], "ping", 4);
            CHECK_NEAR((double)(bench_now(b) - from), 40e6, 1.5e6);
            CHECK(bench_drives(b, pins[k]) == NH_Z);
            peer_says(pins[k], "pong", 1e6);
            bench_wire(b, pins[k], NH_Z);
            for (int i = 0; i < 4; i++)
                CHECK(hal_half_get(wires[k]) == "pong"[i]);
            CHECK(hal_half_get(wires[k]) == -1);
        }
        CHECK(hal_half_init(wires[k], 12000000, HAL_NO_PIN) == HAL_ERANGE);
        /* 42 MHz / 17 and 84 MHz / 33 are 1.2 % and 1.8 % off. */
        CHECK(hal_half_init(wires[k], 2500000, HAL_NO_PIN) == HAL_ERANGE);
    }
}

/* A transceiver with a direction pin */
static void half_direction(void) {
    program_start();
    static const hal_half bus = HAL_HALF_OF(HAL_UART(PA2, PA3, USART2));
    bench_wire(b, PIN_PA3, NH_HIGH);
    CHECK(hal_half_init(bus, 500000, HAL_PIN(PA1)) == HAL_OK);
    program_runs(50 * NH_US);
    CHECK(bench_drives(b, PIN_PA1) == NH_LOW);
    nh_time from = bench_now(b);
    hal_half_write(bus, "abc", 3);
    const bench_edge *list;
    int n = bench_edges(b, &list);
    double up = 0, down = 0;
    for (int i = 0; i < n; i++)
        if (list[i].pin == PIN_PA1 && list[i].at >= from)
            *(list[i].high ? &up : &down) = (double)list[i].at;
    CHECK(up && down - up > 60e6 && down - up < 62e6);
    CHECK(bench_drives(b, PIN_PA1) == NH_LOW);
    peer_says(PIN_PA3, "x", 2e6);
    CHECK(hal_half_get(bus) == 'x' && hal_half_get(bus) == -1);
}

/* --------------------------------------------------------------------- SPI */

/* A target in mode 0 or 3 that answers with the complement of what came one byte earlier */
static struct {
    int bit;
    uint8_t in, out, heard[32];
    size_t n;
    bool selected;
    nh_time fall, rise, first, last;
} target;
enum { SELECT = PIN_PB0 };
static void show(void *level) {
    bench_wire(b, PIN_PA6, level ? NH_HIGH : NH_LOW);
}
static void target_sees(int pin, bool high) {
    if (pin == SELECT) {
        target.selected = !high;
        *(high ? &target.rise : &target.fall) = bench_now(b);
        target.bit = 0;
        target.out = 0xa5;
        target.first = 0;
        at(bench_now(b), show, (void *)1);
    } else if (pin == PIN_PA5 && target.selected && high) {
        target.first = target.first ? target.first : bench_now(b);
        target.last = bench_now(b);
        target.in = (uint8_t)(target.in << 1 | bench_level(b, PIN_PA7));
        if (++target.bit == 8) {
            target.heard[target.n++] = target.in;
            target.out = (uint8_t)~target.in;
            target.bit = 0;
        }
    } else if (pin == PIN_PA5 && target.selected) {
        at(bench_now(b), show, (void *)(uintptr_t)(target.out >> (7 - target.bit) & 1));
    }
}

static void spi_exchanges(void) {
    static const hal_spi bus = HAL_SPI(PA5, PA7, PA6, SPI1);
    static const hal_pin select = HAL_PIN(PB0);
    static const struct {
        uint32_t asked, made;
        int mode;
    } rows[] = {{10000000, 5250000, 0}, {1000000, 656250, 3}, {50000000, 42000000, 0}, {42000000, 42000000, 3}};
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        program_start();
        memset(&target, 0, sizeof target);
        hal_pin_write(select, true);
        hal_pin_mode(select, HAL_OUT);
        watch(target_sees);
        CHECK(hal_spi_init(bus, rows[i].asked, rows[i].mode) == HAL_OK);
        CHECK(bench_level(b, PIN_PA5) == (rows[i].mode == 3));
        hal_spi_gap(bus, 100);
        static const uint8_t out[9] = "register";
        uint8_t in[9];
        double bit = 1e12 / rows[i].made;
        hal_spi_exchange(bus, select, out, in, 9);
        CHECK(target.n == 9 && !memcmp(target.heard, out, 9));
        CHECK(in[0] == 0xa5);
        for (int k = 1; k < 9; k++)
            CHECK(in[k] == (uint8_t)~out[k - 1]);
        CHECK(target.first - target.fall >= 100 * NH_NS && target.rise - target.last >= 100 * NH_NS);
        CHECK((double)(target.last - target.first) >= 71 * bit * 0.999);
        target.n = 0;
        CHECK(hal_spi_exchange16(bus, select, 0x1234) == (0xa500 | (uint8_t)~0x12));
        CHECK(target.n == 2 && target.heard[0] == 0x12 && target.heard[1] == 0x34);
        hal_spi_exchange(bus, select, NULL, in, 1);
        CHECK(target.heard[2] == 0 && in[0] == 0xa5);
    }
    CHECK(hal_spi_init(bus, 300000, 0) == HAL_ERANGE);
    static const hal_spi slow = HAL_SPI(PB13, PB15, PB14, SPI2);
    CHECK(hal_spi_init(slow, 165000, 0) == HAL_OK && hal_spi_init(slow, 163000, 0) == HAL_ERANGE);
    nh_time from = bench_now(b);
    hal_spi_exchange(slow, HAL_NO_PIN, NULL, NULL, 2);
    CHECK_NEAR((double)(bench_now(b) - from), 16e12 / 164062.5, 1e6);
}

/* --------------------------------------------------------------------- CAN */

static const hal_can can = HAL_CAN(PA12, PA11, CAN1);
enum { CAN_PORT = NH_CHIP_PORT + 9 };

static void can_starts(uint32_t slow) {
    program_start();
    bench_wire(b, PIN_PA11, NH_HIGH);
    CHECK(hal_can_init(can, slow, 0) == HAL_OK);
    program_runs((nh_time)(12e12 / slow));
}
static void bus_says(uint32_t id, uint8_t flags, const void *data, uint8_t n) {
    nh_msg m = {.id = id, .flags = flags, .length = n, .bit_ps = 1000000};
    memcpy(m.data, data, n);
    bench_tell(b, CAN_PORT, &m);
}

static void can_rates(void) {
    static const struct {
        uint32_t slow, fast;
        int result;
    } rows[] = {
        {1000000, 0, HAL_OK},    {500000, 0, HAL_OK}, {250000, 0, HAL_OK},      {125000, 0, HAL_OK},
        {100000, 0, HAL_OK},     {83333, 0, HAL_OK},  {50000, 0, HAL_OK},       {10000, 0, HAL_OK},
        {800000, 0, HAL_ERANGE}, {0, 0, HAL_ERANGE},  {1200000, 0, HAL_ERANGE}, {1000000, 5000000, HAL_ERANGE},
    };
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        program_start();
        bench_wire(b, PIN_PA11, NH_HIGH);
        CHECK(hal_can_init(can, rows[i].slow, rows[i].fast) == rows[i].result);
        if (rows[i].result)
            continue;
        program_runs(1200 * NH_US);
        const nh_msg *as = bench_listens(b, CAN_PORT);
        CHECK(as && fabs(as->bit_ps * 1e-12 * rows[i].slow - 1) < 0.001);
        /* Read after 80 % */
        uint32_t r = get(0x4000641c), before = (r >> 16 & 15) + 2, all = before + (r >> 20 & 7) + 1;
        CHECK_NEAR((double)before / all, 0.8, 0.025);
    }
}

static void can_sends(void) {
    can_starts(1000000);
    hal_can_frame f = {.id = 0x123, .length = 5, .data = "hello"};
    CHECK(hal_can_send(can, &f) == HAL_OK);
    const nh_msg *m = bench_sending(b, CAN_PORT);
    CHECK(m && m->id == 0x123 && m->length == 5 && !m->flags && !memcmp(m->data, "hello", 5));
    hal_can_frame big = {.id = 0x1abcdef, .extended = true, .length = 8, .data = "12345678"};
    CHECK(hal_can_send(can, &big) == HAL_OK);
    hal_can_frame ask = {.id = 1, .remote = true, .length = 8};
    CHECK(hal_can_send(can, &ask) == HAL_OK);
    CHECK(hal_can_send(can, &ask) == HAL_EFULL);
    /* Repeated until somebody acknowledges; the order stays although the last one is more urgent. */
    bench_over(b, CAN_PORT, false);
    CHECK(bench_sending(b, CAN_PORT)->id == 0x123);
    bench_over(b, CAN_PORT, true);
    m = bench_sending(b, CAN_PORT);
    CHECK(m->id == 0x1abcdef && m->flags == NH_EXTENDED && m->length == 8 && !memcmp(m->data, big.data, 8));
    bench_over(b, CAN_PORT, true);
    m = bench_sending(b, CAN_PORT);
    CHECK(m->id == 1 && m->flags == NH_REMOTE && m->length == 8);
    bench_over(b, CAN_PORT, true);
    CHECK(!bench_sending(b, CAN_PORT));
    static const hal_can_frame wrong[] = {
        {.id = 0x800}, {.id = 1u << 29, .extended = true}, {.length = 9}, {.fd = true}, {.fast = true},
    };
    for (size_t i = 0; i < sizeof wrong / sizeof *wrong; i++)
        CHECK(hal_can_send(can, &wrong[i]) == HAL_ERANGE);
}

static void can_receives(void) {
    can_starts(1000000);
    hal_can_frame f;
    bus_says(0x100, 0, "ab", 2);
    CHECK(!hal_can_get(can, &f)); /* nothing before hal_can_accept() */
    CHECK(hal_can_accept(can, 0x100, 0x7f0, false) == HAL_OK);
    CHECK(hal_can_accept(can, 0x1230000, 0x1fff0000, true) == HAL_OK);
    bus_says(0x105, 0, "ab", 2);
    bus_says(0x115, 0, "ab", 2);
    bus_says(0x105, NH_EXTENDED, "ab", 2);
    bus_says(0x1234567, NH_EXTENDED, "01234567", 8);
    bus_says(0x10f, NH_REMOTE, "", 0);
    program_runs(20 * NH_US);
    CHECK(hal_can_get(can, &f) && f.id == 0x105 && !f.extended && f.length == 2 && !memcmp(f.data, "ab", 2));
    CHECK(hal_can_get(can, &f) && f.id == 0x1234567 && f.extended && f.length == 8);
    CHECK(!memcmp(f.data, "01234567", 8));
    CHECK(hal_can_get(can, &f) && f.id == 0x10f && f.remote);
    CHECK(!hal_can_get(can, &f));
    /* The buffer; what finds no room is counted. */
    for (uint32_t i = 0; i < HAL_CAN_BUFFER + 4; i++) {
        bus_says(0x100, 0, &i, 1);
        program_runs(50 * NH_US);
    }
    CHECK(hal_can_status(can).lost == 4);
    for (uint32_t i = 0; i < HAL_CAN_BUFFER; i++)
        CHECK(hal_can_get(can, &f) && f.data[0] == i);
    CHECK(!hal_can_get(can, &f));
    int more = 2;
    while (hal_can_accept(can, 1, 0x7ff, more & 1) == HAL_OK)
        more++;
    CHECK(more == 14);
    /* The second bus has its own filters. */
    static const hal_can other = HAL_CAN(PB6, PB5, CAN2);
    bench_wire(b, PIN_PB5, NH_HIGH);
    CHECK(hal_can_init(other, 1000000, 0) == HAL_OK && hal_can_accept(other, 0x22, 0x7ff, false) == HAL_OK);
    program_runs(12 * NH_US);
    nh_msg m = {.id = 0x22, .bit_ps = 1000000};
    bench_tell(b, CAN_PORT + 1, &m);
    bus_says(0x22, 0, "", 0);
    program_runs(20 * NH_US);
    CHECK(hal_can_get(other, &f) && f.id == 0x22 && !hal_can_get(other, &f) && !hal_can_get(can, &f));
}

static void can_trouble(void) {
    can_starts(1000000);
    hal_can_frame f = {.id = 1};
    CHECK(hal_can_accept(can, 0, 0, false) == HAL_OK);
    CHECK(hal_can_send(can, &f) == HAL_OK && hal_can_send(can, &f) == HAL_OK);
    for (int i = 0; i < 16; i++) {
        CHECK(hal_can_status(can).state == HAL_CAN_ACTIVE && hal_can_status(can).send_errors == 8 * i);
        bench_spoil(b, CAN_PORT);
    }
    CHECK(hal_can_status(can).state == HAL_CAN_PASSIVE);
    for (int i = 0; i < 16; i++)
        bench_spoil(b, CAN_PORT);
    nh_time off = bench_now(b);
    program_runs(NH_US);
    CHECK(hal_can_status(can).state == HAL_CAN_OFF);
    CHECK(hal_can_send(can, &f) == HAL_EBUS);
    /* Back after 128 times 11 bits at the earliest, empty and without errors */
    program_runs_to(off + (128 * 11 - 1) * NH_US);
    CHECK(hal_can_status(can).state == HAL_CAN_OFF);
    program_runs(13 * NH_US);
    hal_can_health h = hal_can_status(can);
    CHECK(h.state == HAL_CAN_ACTIVE && !h.send_errors && !h.receive_errors && !bench_sending(b, CAN_PORT));
    CHECK(hal_can_send(can, &f) == HAL_OK && bench_sending(b, CAN_PORT));
    bench_over(b, CAN_PORT, true);
    bus_says(7, 0, "", 0);
    program_runs(NH_US);
    CHECK(hal_can_get(can, &f) && f.id == 7); /* the filter is still there */
}

int main(void) {
    RUN(half_wire);
    RUN(half_direction);
    RUN(spi_exchanges);
    RUN(can_rates);
    RUN(can_sends);
    RUN(can_receives);
    RUN(can_trouble);
    return verdict();
}
