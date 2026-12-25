/* The Ra-02 and its driver against Semtech's datasheet SX1276/77/78/79, revision 4. How long a frame of 23 bytes
 * is on the air is from the calculator of The Things Network, thethingsnetwork.org/airtime-calculator. */
#include "model/lora/lora.h"
#include "pins.h"
#include "sx1278_drv.h"

#include <math.h>

extern const nh_model ra_02;

#define MHZ 433.92e6

static sx1278 radio_of(uint8_t sf, sx1278_bandwidth width, int8_t dbm) {
    return (sx1278){.wires = {.cs = PIN_NSS, .sck = PIN_SCK, .mosi = PIN_MOSI, .miso = PIN_MISO},
                    .reset = PIN_RESET,
                    .dio0 = PIN_DIO0,
                    .set = {.hertz = (uint32_t)MHZ, .spreading = sf, .bandwidth = width, .coding = 1, .dbm = dbm}};
}
static void pass(bench *b, double seconds) {
    bench_run(b, bench_now(b) + (nh_time)(seconds * (double)NH_S));
}
static bench *module(void) {
    bench *b = bench_new(&ra_02, 17);
    bench_volts(b, PIN_3V3, 3.3);
    bench_wire(b, PIN_NSS, NH_HIGH);
    bench_wire(b, PIN_SCK, NH_LOW);
    bench_wire(b, PIN_MOSI, NH_LOW);
    bench_wire(b, PIN_RESET, NH_HIGH);
    bench_power(b, true);
    pins_of(b, 0, 0);
    pass(b, 10.1e-3);
    return b;
}
static void put(uint8_t at, uint8_t value) {
    uint8_t bytes[2] = {(uint8_t)(at | 0x80), value};
    spi_hand w = radio_of(7, SX1278_125K, 14).wires;
    spi_hand_exchange(&w, bytes, NULL, 2);
}
static uint8_t get(uint8_t at) {
    uint8_t bytes[2] = {at, 0};
    spi_hand w = radio_of(7, SX1278_125K, 14).wires;
    spi_hand_exchange(&w, bytes, bytes, 2);
    return bytes[1];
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
    f.slow = sf > 10;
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

/* Section 6.4: what the registers hold after a reset, all in one transfer; and that it is no other chip. */
static void what_it_starts_with(void) {
    static const uint8_t PAGE[] = {/* 0x1d */ 0x72, 0x70, 0x64, 0x00, 0x08, 0x01, 0xff};
    bench *b = module();
    CHECK(get(0x01) == 0x09 && get(0x42) == 0x12);
    CHECK(get(0x06) == 0x6c && get(0x07) == 0x80 && get(0x08) == 0 && get(0x09) == 0x4f && get(0x0b) == 0x2b);
    /* LongRangeMode only from sleep. */
    put(0x01, 0x08);
    put(0x01, 0x88);
    CHECK(get(0x01) == 0x88);
    spi_hand w = radio_of(7, SX1278_125K, 14).wires;
    uint8_t burst[1 + sizeof PAGE] = {0x1d};
    spi_hand_exchange(&w, burst, burst, sizeof burst);
    CHECK(!memcmp(burst + 1, PAGE, sizeof PAGE));
    CHECK(get(0x0e) == 0x80 && get(0x39) == 0x12 && get(0x33) == 0x27);
    /* While something is written its old value comes back, page 80. */
    uint8_t swap[3] = {0x20 | 0x80, 0x01, 0x02};
    spi_hand_exchange(&w, swap, swap, 3);
    CHECK(swap[1] == 0x00 && swap[2] == 0x08 && get(0x20) == 1 && get(0x21) == 2);
    CHECK(bench_load(b, PIN_3V3) < 1e-6 && bench_faults(b) == 0);
    bench_free(b);
}

static void sends(void) {
    static const struct {
        int sf;
        double ms;
    } AIR[] = {{7, 61.7}, {8, 113.2}, {9, 205.8}, {10, 370.7}, {12, 1482.8}};
    for (int i = 0; i < 5; i++) {
        bench *b = module();
        sx1278 r = radio_of((uint8_t)AIR[i].sf, SX1278_125K, 14);
        CHECK(sx1278_init(&r) == HAL_OK);
        CHECK_NEAR(sx1278_airtime_us(&r, 23) * 1e-3, AIR[i].ms, 0.1);
        nh_time from = bench_now(b);
        CHECK(sx1278_send(&r, "twenty-three bytes long", 23) == HAL_OK);
        double took = (double)(bench_now(b) - from) * 1e-9;
        CHECK(took > AIR[i].ms && took < AIR[i].ms + 6);
        size_t n;
        const lora_frame *f = bench_aired(b, &n);
        CHECK(n == sizeof *f && f->size == 23 && !memcmp(f->data, "twenty-three bytes long", 23));
        CHECK_NEAR((double)lora_length(f) * 1e-9, AIR[i].ms, 0.1);
        CHECK_NEAR(f->hertz, MHZ, 31);
        CHECK(f->sync == 0x1424 && f->preamble == 8 && f->has_header && f->has_crc && !f->inverted);
        CHECK_NEAR(f->dbm, 14, 1e-9);
        CHECK(get(0x01) == 0x89 && !bench_level(b, PIN_DIO0));
        CHECK(sx1278_send(&r, "", 0) == HAL_ERANGE);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* Tables 6, 7 and 10. */
static void what_it_draws_and_when(void) {
    bench *b = module();
    CHECK_NEAR(bench_load(b, PIN_3V3), 1.6e-3, 1e-6);
    sx1278 r = radio_of(7, SX1278_125K, 17);
    CHECK(sx1278_init(&r) == HAL_OK && sx1278_listen(&r) == HAL_OK);
    CHECK_NEAR(bench_load(b, PIN_3V3), 11.5e-3, 1e-6);
    put(0x01, 0x89);
    put(0x22, 200);
    put(0x01, 0x8b);
    CHECK_NEAR(bench_load(b, PIN_3V3), 5.8e-3, 1e-6);
    pass(b, 1e-3);
    CHECK_NEAR(bench_load(b, PIN_3V3), 87e-3, 1e-6);
    put(0x01, 0x89);
    /* The frame that was under way broke off, and that is heard. */
    size_t n;
    CHECK(((const lora_frame *)bench_aired(b, &n))->broken_off);
    /* +20 dBm need more than the 100 mA that RegOcp allows after a reset: here 140 mA. */
    put(0x4d, 0x87);
    put(0x0b, 0x31);
    put(0x01, 0x8b);
    pass(b, 1e-3);
    CHECK_NEAR(bench_load(b, PIN_3V3), 120e-3, 1e-6);
    CHECK_NEAR(((const lora_frame *)bench_aired(b, &n))->dbm, 20, 1e-9);
    put(0x01, 0x89);
    CHECK(sx1278_sleep(&r) == HAL_OK && bench_load(b, PIN_3V3) < 1e-6);
    CHECK(sx1278_listen(&r) == HAL_OK);
    lora_frame f = frame(b, 7, -80, "awake");
    whole(b, &f);
    char text[8];
    CHECK(sx1278_received(&r, text, sizeof text) == 5 && !memcmp(text, "awake", 5));
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Table 10, band 3 with 125 kHz, and section 5.5.5 for how loud it was. */
static void how_well_it_hears(void) {
    static const struct {
        int sf;
        double dbm;
    } LEAST[] = {{7, -125}, {9, -131}, {12, -137}};
    char text[16];
    for (int i = 0; i < 3; i++) {
        bench *b = module();
        sx1278 r = radio_of((uint8_t)LEAST[i].sf, SX1278_125K, 14);
        CHECK(sx1278_init(&r) == HAL_OK && sx1278_listen(&r) == HAL_OK);
        lora_frame f = frame(b, LEAST[i].sf, LEAST[i].dbm - 0.5, "faint");
        whole(b, &f);
        CHECK(sx1278_received(&r, text, sizeof text) == 0);
        f = frame(b, LEAST[i].sf, LEAST[i].dbm + 0.5, "faint");
        whole(b, &f);
        CHECK(sx1278_received(&r, text, sizeof text) == 5);
        CHECK(r.snr < 0);
        CHECK_NEAR(r.rssi, LEAST[i].dbm + 0.5, 1.1);
        for (double dbm = -100; dbm < -30; dbm += 7) {
            f = frame(b, LEAST[i].sf, dbm, "loud");
            whole(b, &f);
            CHECK(sx1278_received(&r, text, sizeof text) == 4 && !memcmp(text, "loud", 4));
            CHECK_NEAR(r.rssi, dbm, 1.1);
            CHECK(r.snr >= 10);
        }
        /* It says how far off the other one is, page 37: 5 kHz higher there is -5 kHz. */
        f = frame(b, LEAST[i].sf, -80, "off");
        f.hertz += 5e3;
        whole(b, &f);
        int32_t fei = (get(0x28) & 15) << 16 | get(0x29) << 8 | get(0x2a);
        fei = fei >= 0x80000 ? fei - 0x100000 : fei;
        CHECK_NEAR(fei * 16777216.0 / 32e6 * 125 / 500, -5e3, 31);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* Whoever is set otherwise, or comes too late, hears nothing. */
static void whom_it_does_not_hear(void) {
    bench *b = module();
    sx1278 r = radio_of(7, SX1278_125K, 14);
    char text[16];
    CHECK(sx1278_init(&r) == HAL_OK && sx1278_listen(&r) == HAL_OK);
    for (int i = 0; i < 6; i++) {
        lora_frame f = frame(b, i == 0 ? 8 : 7, -80, "other");
        if (i == 1)
            f.hertz += 200e3;
        if (i == 2)
            f.sync = 0x3444;
        if (i == 3)
            f.bandwidth = 250000;
        if (i == 4)
            f.inverted = true;
        if (i == 5) /* page 40: longer than the preamble it was told of */
            f.preamble = 9;
        whole(b, &f);
        CHECK(sx1278_received(&r, text, sizeof text) == 0);
    }
    /* Awake again when most of the preamble is over. */
    put(0x01, 0x89);
    lora_frame f = frame(b, 7, -80, "late");
    bench_radio(b, &f, sizeof f);
    pass(b, 6e-3);
    CHECK(sx1278_listen(&r) == HAL_OK);
    bench_run(b, lora_ends(&f) + NH_MS);
    CHECK(sx1278_received(&r, text, sizeof text) == 0);
    f = frame(b, 7, -80, "in time");
    whole(b, &f);
    CHECK(sx1278_received(&r, text, 3) == 7 && !memcmp(text, "in ", 3));
    /* Nobody can say that a frame without a checksum is whole. */
    f = frame(b, 7, -80, "unsure");
    f.has_crc = false;
    whole(b, &f);
    CHECK(sx1278_received(&r, text, sizeof text) == HAL_EDATA);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Two at once: both are lost if they are as loud, and the louder one is heard else. */
static void two_at_once(void) {
    for (int louder = 0; louder < 2; louder++) {
        bench *b = module();
        sx1278 r = radio_of(7, SX1278_125K, 14);
        char text[16];
        CHECK(sx1278_init(&r) == HAL_OK && sx1278_listen(&r) == HAL_OK);
        /* The second one comes when the header of the first is through. */
        lora_frame one = frame(b, 7, louder ? -70 : -80, "the first of the two"), two;
        bench_radio(b, &one, sizeof one);
        bench_run(b, one.begins + lora_to_header(&one) + NH_MS);
        CHECK(get(0x12) == 0x10 && (get(0x18) & 0x0f) == 0x0f);
        two = frame(b, 7, -80, "the second of the two");
        bench_radio(b, &two, sizeof two);
        bench_run(b, lora_ends(&two) + NH_MS);
        int n = sx1278_received(&r, text, sizeof text);
        CHECK(louder ? n == 20 && !memcmp(text, "the first of the", 16) : n == HAL_EDATA);
        two = frame(b, 7, -80, "alone");
        whole(b, &two);
        CHECK(sx1278_received(&r, text, sizeof text) == 5);
        bench_free(b);
    }
}

/* Pages 40 to 45: one frame only and its window, detection, and what the DIO say. */
static void the_rest_of_it(void) {
    bench *b = module();
    sx1278 r = radio_of(7, SX1278_125K, 14);
    CHECK(sx1278_init(&r) == HAL_OK);
    CHECK(bench_level(b, PIN_DIO5));
    /* 100 symbols of 1.024 ms. */
    put(0x01, 0x8e);
    pass(b, 102e-3);
    CHECK(get(0x12) == 0 && get(0x01) == 0x8e && !bench_level(b, PIN_DIO1));
    pass(b, 1e-3);
    CHECK(get(0x12) == 0x80 && get(0x01) == 0x89 && bench_level(b, PIN_DIO1));
    put(0x12, 0x80);
    CHECK(get(0x12) == 0 && !bench_level(b, PIN_DIO1));
    /* One that is masked does not come. */
    put(0x11, 0x80);
    put(0x01, 0x8e);
    pass(b, 0.11);
    CHECK(get(0x12) == 0 && get(0x01) == 0x89);
    put(0x11, 0);
    /* A frame that has begun within the window goes on behind its end, and then it is standby. */
    put(0x01, 0x8e);
    pass(b, 90e-3);
    lora_frame f = frame(b, 7, -80, "much longer than the window is");
    whole(b, &f);
    CHECK(get(0x12) == 0x50 && get(0x01) == 0x89 && bench_level(b, PIN_DIO0) && get(0x13) == f.size);
    CHECK((get(0x18) & 0x1f) == 0x10);
    /* In the other mode the next one lies behind the last, and is counted. */
    put(0x12, 0xff);
    put(0x0f, 0x40);
    put(0x01, 0x8d);
    pass(b, 1e-3);
    for (int i = 0; i < 2; i++) {
        f = frame(b, 7, -80, "12345678");
        whole(b, &f);
    }
    CHECK(get(0x10) == 0x48 && get(0x25) == 0x50 && get(0x15) == 2 && get(0x17) == 2);
    put(0x0d, 0x4a);
    CHECK(get(0x00) == '3' && get(0x00) == '4' && get(0x0d) == 0x4c);
    /* 1.92 symbols: figure 12. The receiver is off after 160 chips, 1.28 ms. */
    put(0x40, 0x80);
    for (int busy = 0; busy < 2; busy++) {
        put(0x01, 0x89);
        put(0x12, 0xff);
        f = frame(b, 7, -80, "somebody");
        if (busy)
            bench_radio(b, &f, sizeof f);
        put(0x01, 0x8f);
        pass(b, 1e-3);
        CHECK_NEAR(bench_load(b, PIN_3V3), 11.5e-3, 1e-6);
        pass(b, 0.8e-3);
        CHECK_NEAR(bench_load(b, PIN_3V3), 6e-3, 1e-6);
        CHECK(!bench_level(b, PIN_DIO0));
        pass(b, 0.4e-3);
        CHECK(bench_level(b, PIN_DIO0) && get(0x12) == (busy ? 0x05 : 0x04) && get(0x01) == 0x89);
        CHECK(bench_level(b, PIN_DIO4) == busy);
        pass(b, 0.1);
    }
    CHECK(bench_faults(b) == 0);
    /* Sleep forgets what lies in the FIFO. */
    put(0x01, 0x88);
    put(0x01, 0x89);
    put(0x0d, 0x4a);
    CHECK(get(0x00) == 0);
    bench_free(b);
}

static bool complains(bench *b, const char *of) {
    return bench_faults(b) == 1 && strstr(bench_log(b), of);
}
static void what_is_wrong(void) {
    /* Each: registers that are written behind the driver's back, and what the model says as it sends. */
    static const struct {
        uint8_t at, value;
        const char *says;
    } WRONG[] = {
        {0x09, 0x7f, "sends out of RFO"},     {0x4d, 0x87, "RegOcp allows 100 mA"},
        {0x06, 0xd9, "in none of the bands"}, {0x1e, 0x64, "SF6 works without a header only"},
        {0x31, 0xc5, "RegDetectOptimize"},    {0x24, 5, "does not hop"},
        {0x1d, 0xa2, "does not exist"},
    };
    for (size_t i = 0; i < sizeof WRONG / sizeof *WRONG; i++) {
        bench *b = module();
        sx1278 r = radio_of(7, SX1278_125K, 17);
        CHECK(sx1278_init(&r) == HAL_OK);
        put(WRONG[i].at, WRONG[i].value);
        CHECK(bench_faults(b) == 0);
        sx1278_send(&r, "x", 1);
        CHECK(complains(b, WRONG[i].says));
        bench_free(b);
    }

    bench *b = module();
    put(0x01, 0x89);
    CHECK(complains(b, "LongRangeMode changes in sleep only") && get(0x01) == 0x09);
    bench_free(b);

    b = module();
    sx1278 r = radio_of(7, SX1278_125K, 14);
    CHECK(sx1278_init(&r) == HAL_OK && sx1278_listen(&r) == HAL_OK);
    put(0x07, 0x7a);
    CHECK(complains(b, "0x07 is written while it sends or listens"));
    bench_free(b);

    /* 5 ms after a reset. */
    b = module();
    hal_pin_write(PIN_RESET, false);
    hal_delay_us(200);
    hal_pin_write(PIN_RESET, true);
    pass(b, 4e-3);
    CHECK(get(0x42) == 0 && complains(b, "before it is there"));
    pass(b, 1e-3);
    CHECK(get(0x42) == 0x12);
    bench_free(b);

    /* Without a chip, and with settings that no chip can do. */
    b = module();
    bench_power(b, false);
    CHECK(sx1278_init(&r) == HAL_ENACK);
    r.set.dbm = 18;
    CHECK(sx1278_init(&r) == HAL_ERANGE);
    bench_free(b);
}

static uint32_t any(void) {
    static uint32_t seed = 1;
    seed = seed * 1664525u + 1013904223u;
    return seed >> 16;
}
/* Any registers with anything in them, and any frames, do no harm. A driver still finds its way afterwards. */
static void anything_goes(void) {
    static const uint8_t MODES[] = {0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8d, 0x8e, 0x8f};
    spi_hand w = radio_of(7, SX1278_125K, 14).wires;
    bench *b = module();
    sx1278 r = radio_of(7, SX1278_125K, 14);
    for (int i = 0; i < 6000; i++) {
        if (i % 300 == 0)
            CHECK(sx1278_init(&r) == HAL_OK);
        uint8_t bytes[12];
        for (int k = 0; k < 12; k++)
            bytes[k] = (uint8_t)any();
        if (any() % 2) {
            put(0x01, MODES[any() % 8]);
        } else {
            bytes[0] = (uint8_t)(any() % 0x50 | (any() % 8 ? 0x80 : 0));
            spi_hand_exchange(&w, bytes, bytes, 1 + (any() % 4 ? 1 : any() % 11));
        }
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
        CHECK(amps > 0 && amps < 0.121);
    }
    CHECK(sx1278_init(&r) == HAL_OK && sx1278_listen(&r) == HAL_OK);
    pass(b, 3);
    lora_frame f = frame(b, 7, -80, "still");
    whole(b, &f);
    char text[8];
    CHECK(sx1278_received(&r, text, sizeof text) == 5 && !memcmp(text, "still", 5));
    bench_free(b);
}

int main(void) {
    what_it_starts_with();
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
