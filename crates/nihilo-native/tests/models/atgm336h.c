/* The ATGM336H against its manual, and the reader of NMEA 0183 against sentences that others
 * have published. */
#include "bench.h"
#include "nmea.h"

#include <string.h>

extern const nh_model atgm336h;

static const double BIT = 1.0 / 9600;

static bench *switched_on(double first_fix) {
    bench *b = bench_new(&atgm336h, 18);
    bench_volts(b, PIN_VCC, 3.3);
    bench_volts(b, PIN_VBAT, 3.3);
    bench_wire(b, PIN_RXD, NH_HIGH);
    bench_stimulus(b, STIM_SKY, 1);
    bench_stimulus(b, STIM_FIRST_FIX, first_fix);
    bench_stimulus(b, STIM_LATITUDE, -33.856789);
    bench_stimulus(b, STIM_LONGITUDE, 151.215297);
    bench_stimulus(b, STIM_ALTITUDE, 12.3);
    bench_stimulus(b, STIM_SPEED, 10);
    bench_stimulus(b, STIM_COURSE, 270);
    bench_power(b, true);
    return b;
}

/* What a receiver with 9600 baud makes of the edges at TXD. */
static int heard(bench *b, char *text, int room) {
    const bench_edge *e;
    int n = bench_edges(b, &e), got = 0;
    double from = -1;
    bool high = true;
    unsigned byte = 0;
    int bits = 10; /* looked at; 10: waits */
    for (int i = 0; i <= n; i++) {
        if (i < n && e[i].pin != PIN_TXD)
            continue;
        double at = i < n ? (double)e[i].at / NH_S : 1e9;
        while (bits < 10 && from + (bits + 0.5) * BIT < at) {
            CHECK((bits > 0 || !high) && (bits < 9 || high));
            if (bits > 0 && bits < 9)
                byte |= (unsigned)high << (bits - 1);
            if (++bits == 10 && got < room - 1)
                text[got++] = (char)byte;
        }
        if (i < n && bits == 10 && high && !e[i].high) {
            from = at;
            bits = 0;
            byte = 0;
        }
        if (i < n)
            high = e[i].high;
    }
    text[got] = 0;
    return got;
}

static nmea_place read_all(const char *text, uint32_t good) {
    nmea n;
    memset(&n, 0, sizeof n);
    for (; *text; text++)
        nmea_take(&n, *text);
    CHECK(n.good == good && n.bad == 0);
    return n.place;
}

static void says_where_it_is(void) {
    static char text[8000];
    bench *b = switched_on(3);
    CHECK_NEAR(bench_load(b, PIN_VCC), 25e-3, 1e-9);
    bench_run(b, (nh_time)(1.9 * NH_S));
    CHECK(heard(b, text, sizeof text) > 100);
    /* The manual gives this line with its checksum. */
    CHECK(strstr(text, "$GPTXT,01,01,01,ANTENNA OK*35\r\n"));
    nmea_place p = read_all(text, 5);
    CHECK(!p.fix && p.year == 0 && bench_drives(b, PIN_1PPS) == NH_LOW);

    bench_run(b, (nh_time)(2.99 * NH_S));
    CHECK(bench_drives(b, PIN_1PPS) == NH_LOW);
    bench_run(b, (nh_time)(3.01 * NH_S));
    CHECK(bench_drives(b, PIN_1PPS) == NH_HIGH);
    bench_run(b, (nh_time)(3.9 * NH_S));
    CHECK(bench_drives(b, PIN_1PPS) == NH_LOW);
    heard(b, text, sizeof text);
    p = read_all(text, 15);
    CHECK(p.fix && p.year == 2026 && p.month == 12 && p.day == 24);
    CHECK(p.hour == 12 && p.minute == 0 && p.second == 3 && p.satellites == 12);
    CHECK_NEAR(p.latitude_e7, -338567890, 2); /* 1e-5 of a minute */
    CHECK_NEAR(p.longitude_e7, 1512152970, 2);
    CHECK(p.altitude_cm == 1230 && p.course_centideg == 27000);
    CHECK_NEAR(p.speed_mm_s, 10000, 26); /* a tenth of a knot */

    /* Under a roof it knows nothing any more, and begins to search anew. */
    bench_stimulus(b, STIM_SKY, 0);
    bench_run(b, (nh_time)(4.9 * NH_S));
    heard(b, text, sizeof text);
    CHECK(!read_all(text, 20).fix);
    CHECK(!*bench_log(b));

    bench_wire(b, PIN_ON_OFF, NH_LOW);
    CHECK_NEAR(bench_load(b, PIN_VCC), 10e-6, 1e-9);
    bench_wire(b, PIN_RXD, NH_LOW);
    CHECK(!*bench_log(b));
    bench_wire(b, PIN_ON_OFF, NH_HIGH);
    bench_wire(b, PIN_RXD, NH_HIGH);
    bench_wire(b, PIN_RXD, NH_LOW);
    CHECK(strstr(bench_log(b), "commands"));
    bench_free(b);
}

/* Two sentences that stand in most descriptions of NMEA 0183. */
#define GGA "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n"
#define RMC "$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A\r\n"

static void reads_what_others_say(void) {
    nmea_place p = read_all(GGA RMC, 2);
    CHECK(p.fix && p.latitude_e7 == 481173000 && p.longitude_e7 == 115166667);
    CHECK(p.altitude_cm == 54540 && p.satellites == 8 && p.course_centideg == 8440);
    CHECK_NEAR(p.speed_mm_s, 22.4 * 1852 / 3.6, 1);
    CHECK(p.hour == 12 && p.minute == 35 && p.second == 19 && p.day == 23 && p.month == 3);
}

/* Each single wrong bit is noticed, and nothing makes it read or write where it must not. */
static void bears_noise(void) {
    char text[] = RMC;
    for (int bit = 0; bit < 8 * (int)(sizeof text - 3); bit++) {
        nmea n;
        memset(&n, 0, sizeof n);
        text[bit / 8] ^= (char)(1 << bit % 8);
        bool fresh = false;
        for (const char *s = text; s < text + sizeof text - 1; s++)
            fresh |= nmea_take(&n, *s);
        text[bit / 8] ^= (char)(1 << bit % 8);
        CHECK(!fresh && !n.place.fix);
    }
    static const char SOME[] = "$$GNRMC,,,,A,N,99999.9-*0123456789E\r\nGGA,";
    unsigned seed = 1;
    nmea n;
    memset(&n, 0, sizeof n);
    for (long i = 0; i < 2000000; i++) {
        seed = seed * 1664525 + 1013904223;
        nmea_take(&n, SOME[(seed >> 16) % (sizeof SOME - 1)]);
    }
    /* Right checksums around nonsense. */
    for (int i = 0; i < 200000; i++) {
        char line[80] = "$GPRMC,";
        int length = 7;
        if (i & 1)
            memcpy(line, "$GPGGA,", 7);
        for (int k = i % 60; k > 0; k--) {
            seed = seed * 1664525 + 1013904223;
            line[length++] = ",,,,AN.-0123456789WS"[(seed >> 16) % 20];
        }
        unsigned sum = 0;
        for (int k = 1; k < length; k++)
            sum ^= (uint8_t)line[k];
        line[length++] = '*';
        line[length++] = "0123456789ABCDEF"[sum >> 4];
        line[length++] = "0123456789ABCDEF"[sum & 15];
        line[length++] = '\r';
        uint32_t good = n.good;
        n.length = 0;
        for (int k = 0; k < length; k++)
            nmea_take(&n, line[k]);
        CHECK(n.good == good + 1);
        CHECK(n.place.latitude_e7 >= -900000000 && n.place.latitude_e7 <= 910000000 && n.place.month <= 12);
    }
}

int main(void) {
    says_where_it_is();
    reads_what_others_say();
    bears_noise();
    return 0;
}
