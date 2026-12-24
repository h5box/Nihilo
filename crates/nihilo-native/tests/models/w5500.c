/* The W5500 and its driver against WIZnet's datasheet 1.1.0: registers by their addresses, times by the formulas
 * and the example on page 38. */
#include "nh_net.h"
#include "pins.h"
#include "w5500_drv.h"

extern const nh_model w5500;

#define SERVER 0xc0a80366u /* 192.168.3.102 */
static const uint8_t server[4] = {192, 168, 3, 102};

static w5500_chip chip(void) {
    return (w5500_chip){.wires = {.cs = PIN_SCSN, .sck = PIN_SCLK, .mosi = PIN_MOSI, .miso = PIN_MISO},
                        .reset = PIN_RSTN,
                        .mac = {2, 0, 0, 1, 2, 3},
                        .ip = {192, 168, 3, 50},
                        .mask = {255, 255, 255, 0},
                        .gateway = {192, 168, 3, 1}};
}
static void pass(bench *b, double seconds) {
    bench_run(b, bench_now(b) + (nh_time)(seconds * (double)NH_S));
}
static void frame(uint16_t at, uint8_t control, const uint8_t *out, uint8_t *in, size_t n) {
    spi_hand w = chip().wires;
    uint8_t head[3] = {(uint8_t)(at >> 8), (uint8_t)at, control};
    spi_hand_exchange_two(&w, head, 3, out, in, n);
}
static unsigned rd(int block, uint16_t at, int n) {
    uint8_t in[4];
    unsigned v = 0;
    frame(at, (uint8_t)(block << 3), NULL, in, (size_t)n);
    for (int i = 0; i < n; i++)
        v = v << 8 | in[i];
    return v;
}
static void wr(int block, uint16_t at, unsigned v) {
    uint8_t out = (uint8_t)v;
    frame(at, (uint8_t)(block << 3 | 4), &out, NULL, 1);
}

/* The other end of the cable. */
static void cable(bench *b, uint8_t kind) {
    nh_packet m = {.kind = kind, .wired = true, .network = 1};
    bench_radio(b, &m, nh_net_length(&m));
}
static void tell(bench *b, uint16_t station, uint8_t kind, const char *text) {
    nh_packet m = {.kind = kind, .wired = true, .network = 1, .station = station};
    m.length = text ? (uint16_t)strlen(text) : 0;
    memcpy(m.data, text ? text : "", m.length);
    bench_radio(b, &m, nh_net_length(&m));
}
static nh_packet last(const bench *b) {
    nh_packet m;
    size_t n;
    const void *f = bench_aired(b, &n);
    CHECK(nh_net_read(&m, f, n) && m.wired && m.network == 1);
    return m;
}
/* With beacons, as long as the cable is in. */
static void wired(bench *b, double seconds) {
    for (int i = 0; i < seconds * 10; i++) {
        cable(b, NH_NET_HERE);
        pass(b, 0.1);
    }
}

static bench *part(void) {
    bench *b = bench_new(&w5500, 48);
    bench_volts(b, PIN_VDD, 3.3);
    bench_volts(b, PIN_AVDD, 3.3);
    bench_wire(b, PIN_SCSN, NH_HIGH);
    bench_wire(b, PIN_SCLK, NH_LOW);
    bench_wire(b, PIN_MOSI, NH_LOW);
    bench_wire(b, PIN_RSTN, NH_HIGH);
    bench_wire(b, PIN_PMODE0, NH_HIGH);
    bench_wire(b, PIN_PMODE1, NH_HIGH);
    bench_wire(b, PIN_PMODE2, NH_HIGH);
    bench_power(b, true);
    pins_of(b, 0, 0);
    return b;
}
static bench *linked(w5500_chip *d) {
    bench *b = part();
    CHECK(w5500_start(d) == HAL_OK);
    wired(b, 2.2);
    CHECK(w5500_link(d));
    return b;
}
/* Socket 0 in a connection to the server. */
static uint16_t call(bench *b, w5500_chip *d) {
    CHECK(w5500_connect(d, 0, server, 8080) == HAL_OK);
    nh_packet m = last(b);
    CHECK(m.kind == NH_NET_OPEN && m.address == SERVER && m.port == 8080 && m.station >= NH_NET_ON_WIRE);
    CHECK(m.gateway == 0xc0a80332u);
    CHECK(w5500_state(d, 0) == W5500_WAITING && rd(1, 3, 1) == 0x15);
    tell(b, m.station, NH_NET_OPENED, NULL);
    CHECK(w5500_state(d, 0) == W5500_OPEN && rd(1, 3, 1) == 0x17 && rd(1, 2, 1) == 1);
    return m.station;
}

static void registers_after_a_reset(void) {
    bench *b = part();
    pass(b, 2e-3);
    CHECK(rd(0, 0x39, 1) == 4 && rd(0, 0x19, 2) == 0x07d0 && rd(0, 0x1b, 1) == 8);
    CHECK(rd(0, 0x26, 2) == 0xffff && rd(0, 0x1c, 1) == 0x28);
    /* 0b10111XXX, and nothing is plugged in. */
    CHECK(rd(0, 0x2e, 1) == 0xb8);
    for (int n = 0; n < 8; n++) {
        int r = 4 * n + 1;
        CHECK(rd(r, 0, 4) == 0 && rd(r, 0x0a, 2) == 0xffff && rd(r, 0x16, 1) == 0x80);
        CHECK(rd(r, 0x1e, 2) == 0x0202 && rd(r, 0x20, 2) == 0x0800 && rd(r, 0x2c, 1) == 0xff);
        CHECK(rd(r, 0x2d, 2) == 0x4000);
    }
    /* What only it may write. */
    wr(0, 0x39, 9);
    wr(1, 3, 0x17);
    CHECK(rd(0, 0x39, 1) == 4 && rd(1, 3, 1) == 0);
    CHECK(bench_faults(b) == 0);
    /* Too short a reset. */
    bench_wire(b, PIN_RSTN, NH_LOW);
    pass(b, 499e-6);
    bench_wire(b, PIN_RSTN, NH_HIGH);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
}

/* Within a millisecond of the reset it does not listen yet. */
static void pll_first(void) {
    bench *b = part();
    pass(b, 0.5e-3);
    CHECK(rd(0, 0x39, 1) != 4);
    pass(b, 0.6e-3);
    CHECK(rd(0, 0x39, 1) == 4);
    bench_free(b);
}

static void fixed_lengths(void) {
    bench *b = part();
    pass(b, 2e-3);
    /* 2 bytes to GAR and, with CS still low, 1 byte read from VERSIONR. */
    uint8_t out[] = {0, 1, 4 | 2, 10, 20, 0, 0x39, 1, 0}, in[sizeof out];
    spi_hand w = chip().wires;
    spi_hand_exchange(&w, out, in, sizeof out);
    CHECK(rd(0, 1, 4) == 0x0a140000 && in[8] == 4);
    bench_free(b);
}

static void link_and_what_it_draws(void) {
    w5500_chip d = chip();
    bench *b = part();
    CHECK(w5500_start(&d) == HAL_OK && !w5500_link(&d));
    CHECK_NEAR(bench_load(b, PIN_AVDD), 65e-3, 1e-9);
    CHECK(bench_level(b, PIN_LINKLED) && bench_level(b, PIN_SPDLED));
    wired(b, 2.2);
    CHECK(rd(0, 0x2e, 1) == 0xbf && !bench_level(b, PIN_LINKLED) && !bench_level(b, PIN_SPDLED));
    CHECK_NEAR(bench_load(b, PIN_AVDD), 132e-3, 1e-9);
    cable(b, NH_NET_LEAVE);
    CHECK(!w5500_link(&d) && bench_level(b, PIN_LINKLED));
    wired(b, 2.2);
    CHECK(w5500_link(&d));
    /* The switch loses its power without a word. */
    pass(b, 1);
    CHECK(!w5500_link(&d));
    /* 10 Mbit/s and half duplex, then no PHY at all. */
    wr(0, 0x2e, 0x40);
    wr(0, 0x2e, 0xc0);
    wired(b, 2.2);
    CHECK(rd(0, 0x2e, 1) == 0xc1);
    CHECK_NEAR(bench_load(b, PIN_AVDD), 79e-3, 1e-9);
    wr(0, 0x2e, 0x70);
    wr(0, 0x2e, 0xf0);
    wired(b, 2.2);
    CHECK(!w5500_link(&d));
    CHECK_NEAR(bench_load(b, PIN_AVDD), 13e-3, 1e-9);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void to_and_fro(void) {
    w5500_chip d = chip();
    bench *b = linked(&d);
    uint16_t me = call(b, &d);
    char text[64];
    CHECK(w5500_send(&d, 0, "hello", 5) == 5);
    nh_packet m = last(b);
    CHECK(m.kind == NH_NET_DATA && m.length == 5 && memcmp(m.data, "hello", 5) == 0);
    CHECK(w5500_send(&d, 0, "more", 4) == 0 && rd(1, 0x20, 2) == 2043);
    tell(b, me, NH_NET_TAKEN, NULL);
    CHECK(rd(1, 0x20, 2) == 2048 && rd(1, 2, 1) == (1 | 0x10));
    CHECK(w5500_receive(&d, 0, text, sizeof text) == 0);
    tell(b, me, NH_NET_DATA, "good morning");
    CHECK(last(b).kind == NH_NET_TAKEN && rd(1, 0x26, 2) == 12);
    CHECK(w5500_receive(&d, 0, text, 4) == 4 && memcmp(text, "good", 4) == 0);
    CHECK(w5500_receive(&d, 0, text, sizeof text) == 8 && memcmp(text, " morning", 8) == 0);
    w5500_close(&d, 0);
    CHECK(last(b).kind == NH_NET_CLOSE && w5500_state(&d, 0) == W5500_WAITING);
    pass(b, 2e-3);
    CHECK(w5500_state(&d, 0) == W5500_CLOSED && rd(1, 2, 1) & 2);
    /* It knows the connection no more. */
    tell(b, me, NH_NET_DATA, "still there?");
    CHECK(last(b).kind == NH_NET_CLOSE);
    CHECK(w5500_send(&d, 0, "x", 1) == HAL_ENACK);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* TCP's "keepalive": the chip answers by itself, and to a connection that has ended with its end. */
static void still_there(void) {
    w5500_chip d = chip();
    bench *b = linked(&d);
    uint16_t who = call(b, &d);
    tell(b, who, NH_NET_ALIVE, NULL);
    CHECK(last(b).kind == NH_NET_ALIVE && last(b).station == who);
    w5500_close(&d, 0);
    tell(b, who, NH_NET_CLOSE, NULL);
    CHECK(w5500_state(&d, 0) == W5500_CLOSED);
    tell(b, who, NH_NET_ALIVE, NULL);
    CHECK(last(b).kind == NH_NET_CLOSE);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* A dip of the supply is a reset for the chip alone: the next call still comes from the right address. */
static void forgets_who_it_is(void) {
    w5500_chip d = chip();
    bench *b = linked(&d);
    bench_power(b, false);
    pass(b, 10e-3);
    bench_power(b, true);
    pass(b, 10e-3);
    CHECK(rd(0, 0x0f, 4) == 0 && w5500_state(&d, 0) == W5500_CLOSED);
    CHECK(w5500_listen(&d, 1, 80) == HAL_OK && rd(0, 0x0f, 4) == 0xc0a80332u && rd(0, 0x01, 4) == 0xc0a80301u);
    wired(b, 2.2);
    call(b, &d);
    CHECK(bench_faults(b) == 0 && bench_log(b)[0] == 0);
    bench_free(b);
}

/* 2048 bytes are two packets, of 1460 and 588, and the pointers run through 65536 on the way. */
static void many_bytes(void) {
    static uint8_t out[2048], in[2048];
    w5500_chip d = chip();
    bench *b = linked(&d);
    uint16_t me = call(b, &d);
    unsigned seed = 1;
    for (int round = 0; round < 40; round++) {
        wired(b, 0.1);
        for (size_t i = 0; i < sizeof out; i++)
            out[i] = (uint8_t)((seed = seed * 1103515245u + 12345u) >> 16);
        CHECK(w5500_send(&d, 0, out, sizeof out) == 2048);
        nh_packet m = last(b);
        CHECK(m.length == 1460 && memcmp(m.data, out, 1460) == 0);
        tell(b, me, NH_NET_TAKEN, NULL);
        m = last(b);
        CHECK(m.length == 588 && memcmp(m.data, out + 1460, 588) == 0);
        CHECK((rd(1, 2, 1) & 0x10) == (round ? 0x10 : 0));
        tell(b, me, NH_NET_TAKEN, NULL);
        /* The same comes back: the second packet has no room until something is read. */
        m = (nh_packet){.kind = NH_NET_DATA, .wired = true, .network = 1, .station = me, .length = 1460};
        memcpy(m.data, out, 1460);
        bench_radio(b, &m, nh_net_length(&m));
        CHECK(last(b).kind == NH_NET_TAKEN);
        tell(b, me, NH_NET_HERE, NULL);
        bench_radio(b, &m, nh_net_length(&m));
        CHECK(rd(1, 0x26, 2) == 2048);
        CHECK(w5500_receive(&d, 0, in, 1460) == 1460 && memcmp(in, out, 1460) == 0);
        CHECK(rd(1, 0x26, 2) == 1460);
        CHECK(w5500_receive(&d, 0, in, 2048) == 1460 && memcmp(in, out, 1460) == 0);
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* ARPTO = 1.8 s and TCPTO = 31.8 s: the example of page 38. */
static void nobody_answers(void) {
    w5500_chip d = chip();
    bench *b = linked(&d);
    CHECK(w5500_connect(&d, 3, server, 8080) == HAL_OK);
    wired(b, 1.7);
    CHECK(w5500_state(&d, 3) == W5500_WAITING);
    wired(b, 0.2);
    CHECK(w5500_state(&d, 3) == W5500_CLOSED && rd(13, 2, 1) == 8);
    uint16_t me = call(b, &d);
    CHECK(w5500_send(&d, 0, "hello", 5) == 5);
    nh_time begun = bench_now(b);
    wired(b, 31.7);
    CHECK(w5500_state(&d, 0) == W5500_OPEN);
    bench_run(b, begun + 31801 * NH_MS);
    CHECK(w5500_state(&d, 0) == W5500_CLOSED && rd(1, 2, 1) & 8);
    /* Refused: no timeout, just closed. */
    CHECK(w5500_connect(&d, 0, server, 81) == HAL_OK);
    tell(b, me, NH_NET_REFUSED, NULL);
    CHECK(w5500_state(&d, 0) == W5500_CLOSED && rd(1, 2, 1) == 0);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* What was under way when the cable was pulled arrives later, once. */
static void pulled_and_plugged_in_again(void) {
    w5500_chip d = chip();
    bench *b = linked(&d);
    uint16_t me = call(b, &d);
    cable(b, NH_NET_LEAVE);
    CHECK(w5500_send(&d, 0, "lost?", 5) == 5);
    CHECK(last(b).kind == NH_NET_OPEN);
    wired(b, 2.2);
    nh_packet m = last(b);
    CHECK(m.kind == NH_NET_DATA && m.length == 5 && memcmp(m.data, "lost?", 5) == 0);
    cable(b, NH_NET_LEAVE);
    tell(b, me, NH_NET_TAKEN, NULL);
    tell(b, me, NH_NET_DATA, "answer");
    CHECK(rd(1, 0x26, 2) == 0 && rd(1, 0x20, 2) == 2043);
    wired(b, 2.2);
    CHECK(rd(1, 0x26, 2) == 6 && rd(1, 0x20, 2) == 2048 && last(b).kind == NH_NET_TAKEN);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void called_from(bench *b, uint16_t who, uint16_t port) {
    nh_packet m = {.kind = NH_NET_OPEN,
                   .wired = true,
                   .network = 1,
                   .station = who,
                   .address = 0xc0a80332u,
                   .gateway = 0xc0a80378u,
                   .port = port};
    bench_radio(b, &m, nh_net_length(&m));
}
static void answers_callers(void) {
    w5500_chip d = chip();
    bench *b = linked(&d);
    CHECK(w5500_listen(&d, 5, 80) == HAL_OK && rd(21, 3, 1) == 0x14);
    called_from(b, 0x83c0, 81);
    CHECK(last(b).kind == NH_NET_REFUSED && w5500_state(&d, 5) == W5500_WAITING);
    called_from(b, 0x83c0, 80);
    CHECK(last(b).kind == NH_NET_OPENED && last(b).station == 0x83c0);
    CHECK(w5500_state(&d, 5) == W5500_OPEN && rd(21, 0x0c, 4) == 0xc0a80378);
    /* One socket is one caller. */
    called_from(b, 0x83c8, 80);
    CHECK(last(b).kind == NH_NET_REFUSED && last(b).station == 0x83c8);
    tell(b, 0x83c0, NH_NET_DATA, "GET /");
    tell(b, 0x83c0, NH_NET_CLOSE, NULL);
    CHECK(w5500_state(&d, 5) == W5500_ENDED && rd(21, 2, 1) == (1 | 2 | 4));
    char text[8];
    CHECK(w5500_receive(&d, 5, text, sizeof text) == 5 && memcmp(text, "GET /", 5) == 0);
    w5500_close(&d, 5);
    pass(b, 2e-3);
    CHECK(w5500_state(&d, 5) == W5500_CLOSED);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void interrupts(void) {
    w5500_chip d = chip();
    bench *b = linked(&d);
    uint16_t me = call(b, &d);
    CHECK(rd(0, 0x17, 1) == 1 && bench_level(b, PIN_INTN));
    wr(0, 0x18, 1);
    CHECK(!bench_level(b, PIN_INTN));
    wr(1, 2, 1);
    CHECK(rd(1, 2, 1) == 0 && bench_level(b, PIN_INTN));
    /* 37500 steps of 26.67 ns: the next one 1 ms later at the earliest, page 33. */
    wr(0, 0x13, 0x92);
    wr(0, 0x14, 0x7b);
    tell(b, me, NH_NET_DATA, "a");
    CHECK(!bench_level(b, PIN_INTN));
    wr(1, 2, 4);
    CHECK(bench_level(b, PIN_INTN));
    tell(b, me, NH_NET_DATA, "b");
    pass(b, 0.5e-3);
    CHECK(bench_level(b, PIN_INTN));
    pass(b, 0.6e-3);
    CHECK(!bench_level(b, PIN_INTN));
    wr(1, 0x2c, 0);
    CHECK(bench_level(b, PIN_INTN));
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Said aloud rather than done wrongly. */
static void what_it_does_not_do(void) {
    w5500_chip d = chip();
    bench *b = linked(&d);
    wr(1, 0, 2);
    wr(1, 1, 1);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "TCP only"));
    /* 16 KiB for the first socket leave nothing for the second. */
    wr(1, 0x1e, 16);
    wr(5, 0, 1);
    wr(5, 1, 1);
    CHECK(bench_faults(b) == 2 && strstr(bench_log(b), "no buffer"));
    bench_free(b);
    b = linked(&d);
    uint8_t away[4] = {10, 0, 0, 1};
    for (int i = 0; i < 4; i++)
        wr(0, (uint16_t)(1 + i), 0);
    CHECK(w5500_connect(&d, 0, away, 80) == HAL_OK);
    /* Another network, and no gateway: nothing leaves. */
    size_t n;
    bench_aired(b, &n);
    CHECK(n == 0 && w5500_state(&d, 0) == W5500_WAITING);
    bench_free(b);
}

/* Anything at any register, and any packet: it may complain, but not leave its memory or hang. */
static void nonsense(void) {
    unsigned seed = 7;
    for (int round = 0; round < 3; round++) {
        w5500_chip d = chip();
        bench *b = linked(&d);
        for (int i = 0; i < 1000; i++) {
#define SOME(n) ((unsigned)((seed = seed * 1103515245u + 12345u) >> 16) % (n))
            unsigned block = SOME(32), what = SOME(4);
            uint16_t at = (uint16_t)(what ? SOME(0x3c) : SOME(65536));
            uint8_t bytes[8];
            for (size_t k = 0; k < sizeof bytes; k++)
                bytes[k] = (uint8_t)(SOME(2) ? 1u << SOME(8) : SOME(256));
            unsigned length = 1 + SOME(8);
            if (what != 3) {
                frame(at, (uint8_t)(block << 3 | 4 | (SOME(8) ? 0 : SOME(4))), bytes, NULL, length);
            } else {
                static nh_packet m;
                m.kind = (uint8_t)SOME(NH_NET_CLOSE + 2);
                m.wired = SOME(8);
                m.network = (uint16_t)(1 + !SOME(8));
                m.station = (uint16_t)(SOME(3) ? 0x8000 | 50 << 3 | SOME(8) : 0x83c0);
                m.port = (uint16_t)SOME(3);
                m.address = 0xc0a80332u;
                m.length = (uint16_t)(SOME(4) ? SOME(8) : SOME(NH_NET_BYTES + 1));
                bench_radio(b, &m, nh_net_length(&m));
            }
            /* Openings and connections more often than chance has it. */
            if (!SOME(6)) {
                unsigned n = SOME(8);
                wr((int)(4 * n + 1), 0, 1);
                static const uint8_t commands[] = {1, 2, 4, 8, 0x10, 0x20, 0x40};
                wr((int)(4 * n + 1), 1, commands[SOME(7)]);
            }
            pass(b, SOME(40) ? 1e-6 : 0.3 * SOME(10));
        }
        bench_free(b);
    }
}

int main(void) {
    registers_after_a_reset();
    pll_first();
    fixed_lengths();
    link_and_what_it_draws();
    to_and_fro();
    still_there();
    forgets_who_it_is();
    many_bytes();
    nobody_answers();
    pulled_and_plugged_in_again();
    answers_callers();
    interrupts();
    what_it_does_not_do();
    nonsense();
    return 0;
}
