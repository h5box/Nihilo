/* The serial ports of hal.h, hal_half.h, hal_spi.h and hal_can.h against what the headers promise. */
#include "program.h"

#ifndef STM32G031
#include "hal_can.h"
#endif
#include "hal_half.h"
#include "hal_spi.h"

#include <math.h>
#include <string.h>

/* ------------------------------------------------------------ serial ports */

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

static const struct {
    hal_uart port;
    int tx, rx;
    uint32_t baud;
} ports[] = {
#ifdef STM32G031
    {HAL_UART(PB6, PB7, USART1), PIN_PB6, PIN_PB7, 115200},
    {HAL_UART(PA2, PA3, USART2), PIN_PA2, PIN_PA3, 1000000},
    {HAL_UART(PA2, PA15, USART2), PIN_PA2, PIN_PA15, 9600},
    {HAL_UART(PA2, PA3, LPUART1), PIN_PA2, PIN_PA3, 460800},
#else
    {HAL_UART(PA9, PA10, USART1), PIN_PA9, PIN_PA10, 115200}, {HAL_UART(PA2, PA3, USART2), PIN_PA2, PIN_PA3, 1000000},
    {HAL_UART(PB10, PB11, USART3), PIN_PB10, PIN_PB11, 9600}, {HAL_UART(PA2, PA3, LPUART1), PIN_PA2, PIN_PA3, 460800},
#ifdef BIG
    {HAL_UART(PC10, PC11, UART4), PIN_PC10, PIN_PC11, 57600}, {HAL_UART(PC12, PD2, UART5), PIN_PC12, PIN_PD2, 250000},
#endif
#endif
};

static void uart_talks(void) {
    static const char text[] = "The quick brown fox jumps over the lazy dog.";
    for (size_t i = 0; i < sizeof ports / sizeof *ports; i++) {
        program_start();
        double bit = 1e12 / ports[i].baud;
        bench_wire(b, ports[i].rx, NH_HIGH);
        hal_uart_init(ports[i].port, ports[i].baud);
        nh_time from = bench_now(b);
        /* The core has to sleep, for the text is longer than the FIFO. */
        hal_uart_puts(ports[i].port, text);
        program_runs((nh_time)(15 * 10 * bit));
        char got[64] = {0};
        CHECK(peer_reads(ports[i].tx, from, bit, got, sizeof got) == sizeof text - 1);
        CHECK(!strcmp(got, text));
        CHECK(hal_uart_get(ports[i].port) == -1);
        peer_says(ports[i].rx, text, 20, bit * 1.02);
        for (int k = 0; k < 20; k++)
            CHECK(hal_uart_get(ports[i].port) == text[k]);
        CHECK(hal_uart_get(ports[i].port) == -1);
    }
}

/* HAL_UART_BUFFER - 1 bytes wait; a broken one is dropped. */
static void uart_buffer(void) {
    program_start();
    bench_wire(b, PIN_PA3, NH_HIGH);
    hal_uart_init(ports[1].port, 1000000);
    for (uint32_t i = 0; i < HAL_UART_BUFFER + 10; i++)
        put_levels(PIN_PA3, (i & 0xff) << 1 | 1 << 9, 10, 1e6);
    for (uint32_t i = 0; i < HAL_UART_BUFFER - 1; i++)
        CHECK(hal_uart_get(ports[1].port) == (int)(i & 0xff));
    CHECK(hal_uart_get(ports[1].port) == -1);
    put_levels(PIN_PA3, 0x55 << 1, 10, 1e6);
    put_levels(PIN_PA3, 3, 2, 1e6);
    put_levels(PIN_PA3, 0x66 << 1 | 1 << 9, 10, 1e6);
    CHECK(hal_uart_get(ports[1].port) == 0x66 && hal_uart_get(ports[1].port) == -1);
}

/* One wire: the chip does not hear itself, lets go at once, and hears the answer. */
static void half_wire(void) {
    program_start();
#ifdef STM32G031
    static const hal_half wire = HAL_HALF(PB6, USART1);
    enum { WIRE = PIN_PB6 };
#else
    static const hal_half wire = HAL_HALF(PA9, USART1);
    enum { WIRE = PIN_PA9 };
#endif
    bench_pull_up(b, WIRE);
    CHECK(hal_half_init(wire, 1000000, HAL_NO_PIN) == HAL_OK);
    program_runs(20 * NH_US);
    CHECK(bench_drives(b, WIRE) == NH_Z);
    nh_time from = bench_now(b);
    hal_half_write(wire, "ping", 4);
    CHECK_NEAR((double)(bench_now(b) - from), 40e6, 1.5e6);
    CHECK(bench_drives(b, WIRE) == NH_Z);
    char got[8] = {0};
    CHECK(peer_reads(WIRE, from, 1e6, got, 8) == 4 && !strcmp(got, "ping"));
    peer_says(WIRE, "pong", 4, 1e6);
    bench_wire(b, WIRE, NH_Z);
    for (int i = 0; i < 4; i++)
        CHECK(hal_half_get(wire) == "pong"[i]);
    CHECK(hal_half_get(wire) == -1);
    CHECK(hal_half_init(wire, 12000000, HAL_NO_PIN) == HAL_ERANGE);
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
    peer_says(PIN_PA3, "x", 1, 2e6);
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

#ifdef STM32G031
enum { SPI_TOO_SLOW = 249999 };
#else
enum { SPI_TOO_SLOW = 600000 };
#endif

static void spi_exchanges(void) {
    static const hal_spi bus = HAL_SPI(PA5, PA7, PA6, SPI1);
    static const hal_pin select = HAL_PIN(PB0);
    static const struct {
        uint32_t asked, made;
        int mode;
#ifdef STM32G031
    } rows[] = {{10000000, 8000000, 0}, {1000000, 1000000, 3}, {50000000, 32000000, 0}, {15999999, 8000000, 3}};
#else
    } rows[] = {{10000000, 5312500, 0}, {1000000, 664062, 3}, {50000000, 42500000, 0}, {42500000, 42500000, 3}};
#endif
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
    CHECK(hal_spi_init(bus, SPI_TOO_SLOW, 0) == HAL_ERANGE);
}

#ifdef HAL_HAS_CAN
/* --------------------------------------------------------------------- CAN */

static const struct {
    hal_can bus;
    int rx;
} cans[HAL_CAN_BUSES] = {
    {HAL_CAN(PA12, PA11, FDCAN1), PIN_PA11},
#ifdef BIG
    {HAL_CAN(PB13, PB12, FDCAN2), PIN_PB12},
    {HAL_CAN(PB4, PB3, FDCAN3), PIN_PB3},
#endif
};
static int which_can; /* that is tried */
#define can cans[which_can].bus
#define CAN_PORT (NH_CHIP_PORT + 16 + which_can)
#define CAN_BASE (0x40006400u + 0x400u * (uint32_t)which_can)

static void can_starts(uint32_t slow, uint32_t fast) {
    program_start();
    bench_wire(b, cans[which_can].rx, NH_HIGH);
    CHECK(hal_can_init(can, slow, fast) == HAL_OK);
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
        {1000000, 0, HAL_OK},       {500000, 0, HAL_OK},        {250000, 0, HAL_OK},
        {125000, 0, HAL_OK},        {1000000, 5000000, HAL_OK}, {500000, 2000000, HAL_OK},
        {1000000, 2500000, HAL_OK}, {1000000, 0, HAL_OK},       {1000000, 8000000, HAL_ERANGE},
        {0, 0, HAL_ERANGE},         {300, 0, HAL_ERANGE},       {1000000, 500000, HAL_ERANGE},
    };
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        program_start();
        bench_wire(b, cans[which_can].rx, NH_HIGH);
        CHECK(hal_can_init(can, rows[i].slow, rows[i].fast) == rows[i].result);
        if (rows[i].result)
            continue;
        program_runs(100 * NH_US);
        const nh_msg *as = bench_listens(b, CAN_PORT);
        CHECK(as && fabs(as->bit_ps * 1e-12 * rows[i].slow - 1) < 0.001);
        CHECK(!(as->flags & NH_FD) == !rows[i].fast);
        CHECK(!rows[i].fast || fabs(as->fast_ps * 1e-12 * rows[i].fast - 1) < 0.001);
        /* Read after 80 %, by the registers of the two rates */
        uint32_t r = get(CAN_BASE + 0x1c), before = (r >> 8 & 0xff) + 2, all = before + (r & 0x7f) + 1;
        CHECK_NEAR((double)before / all, 0.8, 0.02);
        r = get(CAN_BASE + 0x0c), before = (r >> 8 & 31) + 2, all = before + (r >> 4 & 15) + 1;
        CHECK(!rows[i].fast || fabs((double)before / all - 0.8) < 0.025);
        CHECK(rows[i].fast != 5000000 || ((r >> 23 & 1) && get(CAN_BASE + 0x48) >> 8 == before));
    }
}

static void can_sends(void) {
    can_starts(1000000, 5000000);
    hal_can_frame f = {.id = 0x123, .length = 5, .data = "hello"};
    CHECK(hal_can_send(can, &f) == HAL_OK);
    const nh_msg *m = bench_sending(b, CAN_PORT);
    CHECK(m && m->id == 0x123 && m->length == 5 && !m->flags && !memcmp(m->data, "hello", 5));
    hal_can_frame big = {.id = 0x1abcdef, .extended = true, .fd = true, .fast = true, .length = 48};
    for (int i = 0; i < 48; i++)
        big.data[i] = (uint8_t)(3 * i);
    CHECK(hal_can_send(can, &big) == HAL_OK);
    hal_can_frame ask = {.id = 1, .remote = true, .length = 8};
    CHECK(hal_can_send(can, &ask) == HAL_OK);
    CHECK(hal_can_send(can, &ask) == HAL_EFULL);
    /* Repeated until somebody acknowledges; the order stays although the last one is more urgent. */
    bench_over(b, CAN_PORT, false);
    CHECK(bench_sending(b, CAN_PORT)->id == 0x123);
    bench_over(b, CAN_PORT, true);
    m = bench_sending(b, CAN_PORT);
    CHECK(m->id == 0x1abcdef && m->flags == (NH_EXTENDED | NH_FD) && m->fast_ps == 200000);
    CHECK(m->length == 48 && !memcmp(m->data, big.data, 48));
    bench_over(b, CAN_PORT, true);
    m = bench_sending(b, CAN_PORT);
    CHECK(m->id == 1 && m->flags == NH_REMOTE && m->length == 8);
    bench_over(b, CAN_PORT, true);
    CHECK(!bench_sending(b, CAN_PORT));
    static const hal_can_frame wrong[] = {
        {.id = 0x800},
        {.id = 1u << 29, .extended = true},
        {.length = 9},
        {.length = 12},
        {.fd = true, .length = 9},
        {.fast = true},
        {.length = 65, .fd = true},
        {.fd = true, .remote = true},
    };
    for (size_t i = 0; i < sizeof wrong / sizeof *wrong; i++)
        CHECK(hal_can_send(can, &wrong[i]) == HAL_ERANGE);
    can_starts(1000000, 0);
    CHECK(hal_can_send(can, &(hal_can_frame){.fd = true}) == HAL_ERANGE);
}

static void can_receives(void) {
    can_starts(1000000, 5000000);
    hal_can_frame f;
    bus_says(0x100, 0, "ab", 2);
    CHECK(!hal_can_get(can, &f)); /* nothing before hal_can_accept() */
    CHECK(hal_can_accept(can, 0x100, 0x7f0, false) == HAL_OK);
    CHECK(hal_can_accept(can, 0x1230000, 0x1fff0000, true) == HAL_OK);
    bus_says(0x105, 0, "ab", 2);
    bus_says(0x115, 0, "ab", 2);
    bus_says(0x105, NH_EXTENDED, "ab", 2);
    bus_says(0x1234567, NH_EXTENDED | NH_FD, "0123456789abcdefghijklmnopqrstuv", 32);
    bus_says(0x10f, NH_REMOTE, "", 0);
    program_runs(20 * NH_US);
    CHECK(hal_can_get(can, &f) && f.id == 0x105 && !f.extended && f.length == 2 && !memcmp(f.data, "ab", 2));
    CHECK(hal_can_get(can, &f) && f.id == 0x1234567 && f.extended && f.fd && !f.fast && f.length == 32);
    CHECK(!memcmp(f.data, "0123456789abcdefghijklmnopqrstuv", 32));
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
    int more = 0;
    while (hal_can_accept(can, 1, 0x7ff, false) == HAL_OK)
        more++;
    CHECK(more == 27 && hal_can_accept(can, 1, 0x7ff, false) == HAL_EFULL);
    CHECK(hal_can_accept(can, 1, 0x7ff, true) == HAL_OK);
}

static void can_trouble(void) {
    can_starts(1000000, 0);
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
    program_runs_to(off + 128 * 11 * NH_US);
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

/* All that the chip has, at rates of their own; none hears what another one says. */
static void cans_together(void) {
    static const uint32_t rates[] = {1000000, 500000, 250000};
    program_start();
    for (int i = 0; i < HAL_CAN_BUSES; i++) {
        bench_wire(b, cans[i].rx, NH_HIGH);
        CHECK(hal_can_init(cans[i].bus, rates[i], 0) == HAL_OK);
        CHECK(hal_can_accept(cans[i].bus, 0, 0, false) == HAL_OK);
    }
    program_runs(NH_MS);
    for (which_can = 0; which_can < HAL_CAN_BUSES; which_can++) {
        CHECK_NEAR(bench_listens(b, CAN_PORT)->bit_ps * 1e-12 * rates[which_can], 1, 0.001);
        bus_says(0x10 + (uint32_t)which_can, 0, "x", 1);
        CHECK(hal_can_send(can, &(hal_can_frame){.id = 0x20 + (uint32_t)which_can}) == HAL_OK);
    }
    program_runs(NH_MS);
    for (which_can = 0; which_can < HAL_CAN_BUSES; which_can++) {
        hal_can_frame f;
        CHECK(hal_can_get(can, &f) && f.id == 0x10 + (uint32_t)which_can && !hal_can_get(can, &f));
        CHECK(bench_sending(b, CAN_PORT)->id == 0x20 + (uint32_t)which_can);
        bench_over(b, CAN_PORT, true);
        CHECK(!bench_sending(b, CAN_PORT));
    }
    which_can = 0;
}

#endif

int main(void) {
    RUN(uart_talks);
    RUN(uart_buffer);
    RUN(half_wire);
    RUN(half_direction);
    RUN(spi_exchanges);
#ifdef HAL_HAS_CAN
    for (which_can = 0; which_can < HAL_CAN_BUSES; which_can++) {
        RUN(can_rates);
        RUN(can_sends);
        RUN(can_receives);
        RUN(can_trouble);
    }
    RUN(cans_together);
#endif
    return verdict();
}
