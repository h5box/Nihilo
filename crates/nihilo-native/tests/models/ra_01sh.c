/* The Ra-01SH and its driver against Semtech's DS.SX1261-2.W.APP, revision 1.1. How long a frame of 23 bytes is on
 * the air is from the calculator of The Things Network, thethingsnetwork.org/airtime-calculator. */
#include "model/lora/lora.h"
#include "pins.h"
#include "sx126x_drv.h"

#include <math.h>

extern const nh_model ra_01sh;

#define MHZ 868.1e6

static sx126x radio_of(uint8_t sf, sx126x_bandwidth width, int8_t dbm) {
    return (sx126x){.wires = {.cs = PIN_NSS, .sck = PIN_SCK, .mosi = PIN_MOSI, .miso = PIN_MISO},
                    .reset = PIN_RESET,
                    .busy = PIN_BUSY,
                    .dio1 = PIN_DIO1,
                    .set = {.hertz = (uint32_t)MHZ, .spreading = sf, .bandwidth = width, .coding = 1, .dbm = dbm}};
}
static bench *module(void) {
    bench *b = bench_new(&ra_01sh, 17);
    bench_volts(b, PIN_3V3, 3.3);
    bench_volts(b, PIN_TXEN, 0);
    bench_wire(b, PIN_NSS, NH_HIGH);
    bench_wire(b, PIN_SCK, NH_LOW);
    bench_wire(b, PIN_MOSI, NH_LOW);
    bench_wire(b, PIN_RESET, NH_HIGH);
    bench_power(b, true);
    pins_of(b, 0, 0);
    return b;
}
static void pass(bench *b, double seconds) {
    bench_run(b, bench_now(b) + (nh_time)(seconds * (double)NH_S));
}

/* Bytes as they are, and what comes back lies over them. BUSY is waited for, before and after. */
static void raw(bench *b, uint8_t *bytes, size_t n) {
    spi_hand w = radio_of(7, SX126X_125K, 14).wires;
    while (bench_level(b, PIN_BUSY))
        pass(b, 1e-6);
    spi_hand_exchange(&w, bytes, bytes, n);
}
#define RAW(b, ...) raw(b, (uint8_t[]){__VA_ARGS__}, sizeof(uint8_t[]){__VA_ARGS__})
static unsigned irq(bench *b) {
    uint8_t q[4] = {0x12};
    raw(b, q, 4);
    return (unsigned)(q[2] << 8 | q[3]);
}
static unsigned mode(bench *b) {
    uint8_t q[2] = {0xc0};
    raw(b, q, 2);
    return q[1] >> 4 & 7;
}

static lora_frame frame(bench *b, int sf, double dbm, const char *text) {
    lora_frame f;
    memset(&f, 0, sizeof f);
    f.mark = LORA_MARK;
    f.outside = f.has_header = f.has_crc = true;
    f.begins = bench_now(b);
    f.hertz = MHZ;
    f.dbm = dbm;
    f.bandwidth = 125000;
    f.sf = (uint8_t)sf;
    f.cr = 1;
    f.sync = 0x1424;
    f.preamble = 8;
    f.size = (uint8_t)strlen(text);
    memcpy(f.data, text, f.size);
    return f;
}
static void whole(bench *b, const lora_frame *f) {
    bench_radio(b, f, sizeof *f);
    bench_run(b, lora_ends(f) + NH_MS);
}

static void sends(void) {
    static const struct {
        int sf;
        double ms;
    } AIR[] = {{7, 61.7}, {8, 113.2}, {9, 205.8}, {10, 370.7}, {12, 1482.8}};
    for (int i = 0; i < 5; i++) {
        bench *b = module();
        sx126x r = radio_of((uint8_t)AIR[i].sf, SX126X_125K, 14);
        CHECK(sx126x_init(&r) == HAL_OK);
        CHECK_NEAR(sx126x_airtime_us(&r, 23) * 1e-3, AIR[i].ms, 0.1);
        /* The board: DIO2 is TXEN. The driver has to say that DIO2 does this. */
        bench_volts(b, PIN_TXEN, 3.3);
        nh_time from = bench_now(b);
        CHECK(sx126x_send(&r, "twenty-three bytes long", 23) == HAL_OK);
        double took = (double)(bench_now(b) - from) * 1e-9;
        CHECK(took > AIR[i].ms && took < AIR[i].ms + 6);
        size_t n;
        const lora_frame *f = bench_aired(b, &n);
        CHECK(n == sizeof *f && f->size == 23 && !memcmp(f->data, "twenty-three bytes long", 23));
        CHECK_NEAR((double)lora_length(f) * 1e-9, AIR[i].ms, 0.1);
        CHECK_NEAR(f->hertz, MHZ, 1);
        CHECK(f->sync == 0x1424 && f->preamble == 8 && f->has_header && f->has_crc && !f->inverted);
        CHECK_NEAR(f->dbm, 14, 1e-9);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* Tables 3-5, 3-6 and 8-2; page 5 of the module for standby. */
static void what_it_draws_and_when(void) {
    bench *b = module();
    CHECK(bench_level(b, PIN_BUSY));
    pass(b, 3.4e-3);
    CHECK(bench_level(b, PIN_BUSY));
    pass(b, 0.2e-3);
    CHECK(!bench_level(b, PIN_BUSY) && mode(b) == 2);
    CHECK_NEAR(bench_load(b, PIN_3V3), 1.6e-3, 1e-6);
    sx126x r = radio_of(7, SX126X_125K, 22);
    CHECK(sx126x_init(&r) == HAL_OK && sx126x_listen(&r) == HAL_OK);
    pass(b, 200e-6);
    CHECK(mode(b) == 5 && !bench_level(b, PIN_DIO2));
    CHECK_NEAR(bench_load(b, PIN_3V3), 1.6e-3 - 0.6e-3 + 4.6e-3, 1e-6);
    RAW(b, 0x80, 0);
    bench_volts(b, PIN_TXEN, 3.3);
    RAW(b, 0x83, 0, 0, 0);
    pass(b, 1e-3);
    CHECK(mode(b) == 6 && bench_level(b, PIN_DIO2));
    CHECK_NEAR(bench_load(b, PIN_3V3), 1e-3 + 118e-3, 1e-6);
    RAW(b, 0x80, 0);
    pass(b, 1e-3);
    CHECK(mode(b) == 2);
    /* The frame that was under way broke off, and that is heard. */
    size_t n;
    CHECK(((const lora_frame *)bench_aired(b, &n))->broken_off);
    CHECK(sx126x_sleep(&r) == HAL_OK);
    CHECK(bench_load(b, PIN_3V3) < 1e-6 && bench_level(b, PIN_BUSY));
    /* Warm, 340 us; and it still knows everything. */
    CHECK(sx126x_listen(&r) == HAL_OK);
    pass(b, 1e-3);
    lora_frame f = frame(b, 7, -80, "awake");
    whole(b, &f);
    char text[8];
    CHECK(sx126x_received(&r, text, sizeof text) == 5 && !memcmp(text, "awake", 5));
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Table 3-8 with boosted gain, which the driver leaves off: that costs 3 dB. */
static void how_well_it_hears(void) {
    static const struct {
        int sf;
        double dbm;
    } LEAST[] = {{7, -124}, {12, -137}};
    char text[16];
    for (int boosted = 0; boosted < 2; boosted++)
        for (int i = 0; i < 2; i++) {
            bench *b = module();
            sx126x r = radio_of((uint8_t)LEAST[i].sf, SX126X_125K, 14);
            CHECK(sx126x_init(&r) == HAL_OK);
            if (boosted)
                RAW(b, 0x0d, 0x08, 0xac, 0x96);
            CHECK(sx126x_listen(&r) == HAL_OK);
            pass(b, 1e-3);
            double least = LEAST[i].dbm + (boosted ? 0 : 3);
            lora_frame f = frame(b, LEAST[i].sf, least - 0.5, "faint");
            whole(b, &f);
            CHECK(sx126x_received(&r, text, sizeof text) == 0);
            f = frame(b, LEAST[i].sf, least + 0.5, "faint");
            whole(b, &f);
            CHECK(sx126x_received(&r, text, sizeof text) == 5);
            CHECK(r.snr < 0);
            f = frame(b, LEAST[i].sf, -60, "loud");
            whole(b, &f);
            CHECK(sx126x_received(&r, text, sizeof text) == 4 && !memcmp(text, "loud", 4));
            CHECK(r.rssi == -60 && r.snr >= 10);
            bench_free(b);
        }
}

/* Whoever is set otherwise, or comes too late, hears nothing. */
static void whom_it_does_not_hear(void) {
    bench *b = module();
    sx126x r = radio_of(7, SX126X_125K, 14);
    char text[16];
    CHECK(sx126x_init(&r) == HAL_OK && sx126x_listen(&r) == HAL_OK);
    pass(b, 1e-3);
    for (int i = 0; i < 5; i++) {
        lora_frame f = frame(b, i == 0 ? 8 : 7, -80, "other");
        if (i == 1)
            f.hertz += 200e3;
        if (i == 2)
            f.sync = 0x3444;
        if (i == 3)
            f.bandwidth = 250000;
        if (i == 4)
            f.inverted = true;
        whole(b, &f);
        CHECK(sx126x_received(&r, text, sizeof text) == 0);
    }
    /* Awake again when most of the preamble is over. */
    RAW(b, 0x80, 0);
    lora_frame f = frame(b, 7, -80, "late");
    bench_radio(b, &f, sizeof f);
    pass(b, 6e-3);
    CHECK(sx126x_listen(&r) == HAL_OK);
    bench_run(b, lora_ends(&f) + NH_MS);
    CHECK(sx126x_received(&r, text, sizeof text) == 0);
    f = frame(b, 7, -80, "in time");
    whole(b, &f);
    CHECK(sx126x_received(&r, text, sizeof text) == 7);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Two at once: both are lost if they are as loud, and the louder one is heard else. */
static void two_at_once(void) {
    for (int louder = 0; louder < 2; louder++) {
        bench *b = module();
        sx126x r = radio_of(7, SX126X_125K, 14);
        char text[16];
        CHECK(sx126x_init(&r) == HAL_OK && sx126x_listen(&r) == HAL_OK);
        pass(b, 1e-3);
        lora_frame one = frame(b, 7, louder ? -70 : -80, "one"), two = frame(b, 7, -80, "two");
        bench_radio(b, &one, sizeof one);
        pass(b, 2e-3);
        two.begins = bench_now(b);
        bench_radio(b, &two, sizeof two);
        bench_run(b, lora_ends(&two) + NH_MS);
        int n = sx126x_received(&r, text, sizeof text);
        CHECK(louder ? n == 3 && !memcmp(text, "one", 3) : n == HAL_EDATA);
        two = frame(b, 7, -80, "alone");
        whole(b, &two);
        CHECK(sx126x_received(&r, text, sizeof text) == 5);
        bench_free(b);
    }
}

/* Pages 41 and 42, 67, 70: detection, windows, and which mode follows. */
static void the_rest_of_it(void) {
    bench *b = module();
    sx126x r = radio_of(7, SX126X_125K, 14);
    CHECK(sx126x_init(&r) == HAL_OK);
    RAW(b, 0x08, 0x03, 0xff, 0x03, 0xff, 0, 0, 0, 0);
    /* 640 steps of 15.625 us are 10 ms. */
    RAW(b, 0x82, 0, 0x02, 0x80);
    pass(b, 9.9e-3);
    CHECK(irq(b) == 0 && mode(b) == 5);
    pass(b, 0.4e-3);
    CHECK(irq(b) == 0x200 && mode(b) == 2);
    RAW(b, 0x02, 0x03, 0xff);
    CHECK(irq(b) == 0 && !bench_level(b, PIN_DIO1));
    /* A header within the window stops it; then back to the mode that was asked for. */
    RAW(b, 0x93, 0x40);
    RAW(b, 0x8c, 0, 8, 0, 255, 1, 0);
    RAW(b, 0x82, 0, 0x08, 0x00);
    pass(b, 1e-3);
    lora_frame f = frame(b, 7, -80, "much longer than the window is");
    whole(b, &f);
    CHECK(irq(b) == (0x02 | 0x04 | 0x10) && mode(b) == 4);
    /* Two symbols and a half of 1.024 ms. */
    for (int busy = 0; busy < 2; busy++) {
        RAW(b, 0x80, 0);
        RAW(b, 0x02, 0x03, 0xff);
        RAW(b, 0x88, 1, 22, 10, 0, 0, 0, 0);
        f = frame(b, 7, -80, "somebody");
        if (busy)
            bench_radio(b, &f, sizeof f);
        RAW(b, 0xc5);
        pass(b, 2.4e-3);
        CHECK(irq(b) == 0);
        pass(b, 0.3e-3);
        CHECK(irq(b) == (busy ? 0x180 : 0x80) && mode(b) == 2);
        pass(b, 0.1);
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static bool complains(bench *b, const char *of) {
    return bench_faults(b) == 1 && strstr(bench_log(b), of);
}
static void what_is_wrong(void) {
    spi_hand w = radio_of(7, SX126X_125K, 14).wires;
    bench *b = module();
    pass(b, 5e-3);
    RAW(b, 0x80, 0);
    RAW(b, 0x83, 0, 0, 0);
    CHECK(complains(b, "SetPacketType has to come first"));
    bench_free(b);

    b = module();
    uint8_t early[2] = {0x80, 0};
    spi_hand_exchange(&w, early, early, 1); /* in the first 3.5 ms */
    CHECK(complains(b, "while BUSY is high"));
    bench_free(b);

    /* Nobody told DIO2 to turn the switch around. */
    b = module();
    sx126x r = radio_of(7, SX126X_125K, 14);
    CHECK(sx126x_init(&r) == HAL_OK);
    RAW(b, 0x9d, 0);
    CHECK(sx126x_send(&r, "x", 1) == HAL_OK);
    size_t n;
    CHECK(complains(b, "SetDIO2AsRfSwitchCtrl") && ((const lora_frame *)bench_aired(b, &n))->dbm < -10);
    bench_free(b);

    b = module();
    CHECK(sx126x_init(&r) == HAL_OK);
    bench_volts(b, PIN_TXEN, 3.3);
    RAW(b, 0x95, 4, 7, 1, 1);
    CHECK(sx126x_send(&r, "x", 1) == HAL_OK);
    CHECK(complains(b, "SetPaConfig"));
    bench_free(b);

    /* Without a chip, and with settings that no chip can do. */
    b = module();
    bench_power(b, false);
    CHECK(sx126x_init(&r) == HAL_ETIMEOUT);
    r.set.dbm = 23;
    CHECK(sx126x_init(&r) == HAL_ERANGE);
    bench_free(b);
}

static uint32_t any(void) {
    static uint32_t seed = 1;
    seed = seed * 1664525u + 1013904223u;
    return seed >> 16;
}
/* Any commands with anything behind them, and any frames, do no harm. A driver still finds its way afterwards. */
static void anything_goes(void) {
    static const uint8_t KNOWN[] = {0x02, 0x07, 0x08, 0x0d, 0x0e, 0x10, 0x12, 0x13, 0x14, 0x15, 0x17, 0x1d,
                                    0x1e, 0x80, 0x82, 0x83, 0x84, 0x86, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8e,
                                    0x8f, 0x93, 0x95, 0x96, 0x97, 0x98, 0x9d, 0x9f, 0xa0, 0xc0, 0xc1, 0xc5};
    spi_hand w = radio_of(7, SX126X_125K, 14).wires;
    bench *b = module();
    for (int i = 0; i < 6000; i++) {
        uint8_t bytes[20];
        for (int k = 0; k < 20; k++)
            bytes[k] = (uint8_t)(any() % 3 ? any() % 14 : any());
        if (any() % 20)
            bytes[0] = KNOWN[any() % sizeof KNOWN];
        if (any() % 10)
            for (int us = 0; us < 5000 && bench_level(b, PIN_BUSY); us++)
                pass(b, 1e-6);
        spi_hand_exchange(&w, bytes, bytes, 1 + any() % 19);
        if (i % 3 == 0) {
            lora_frame f = frame(b, 5 + (int)(any() % 8), -140 + (double)(any() % 100), "any");
            f.preamble = (uint16_t)(any() % 20);
            f.has_header = any() % 4;
            f.broken_off = any() % 10 == 0;
            f.bandwidth = any() % 10 ? 125000 : any();
            bench_radio(b, &f, any() % 10 ? sizeof f : any() % sizeof f);
        }
        pass(b, 1e-6 * (any() % 2000));
        double amps = bench_load(b, PIN_3V3);
        CHECK(amps > 0 && amps < 0.14);
    }
    bench_volts(b, PIN_TXEN, 0);
    sx126x r = radio_of(7, SX126X_125K, 14);
    CHECK(sx126x_init(&r) == HAL_OK && sx126x_listen(&r) == HAL_OK);
    pass(b, 3);
    lora_frame f = frame(b, 7, -80, "still");
    whole(b, &f);
    char text[8];
    CHECK(sx126x_received(&r, text, sizeof text) == 5 && !memcmp(text, "still", 5));
    bench_free(b);
}

int main(void) {
    sends();
    what_it_draws_and_when();
    how_well_it_hears();
    whom_it_does_not_hear();
    two_at_once();
    the_rest_of_it();
    what_is_wrong();
    anything_goes();
    return 0;
}
