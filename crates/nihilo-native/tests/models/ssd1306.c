/* The display module against the datasheets of the two controllers it can have.
 * Pictures are compared with tables 1-4 and 1-5 of the SSD1315 and with the small
 * reference model that belongs to the facts of the part. */
#include "bench.h"
#include "ssd1315_rows.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>

extern const nh_model ssd1306;

enum { W = 128, H = 64 };

/* The start-up of the module's maker, then an empty memory page by page. */
#define INIT "AE 00 10 40 81 CF A1 C8 A6 A8 3F D3 00 D5 80 D9 F1 DA 12 DB 30 20 02 8D 14"

/* ------------------------------------------------------------------- helpers */

static bool send_bytes(bench *b, const uint8_t *bytes, int n) {
    return bench_i2c_write(b, PORT_I2C, bytes, n, true) == n;
}

/* One transfer, written as in the datasheets; the control byte comes first. */
static bool send(bench *b, const char *hex) {
    uint8_t bytes[64];
    int n = 0;
    for (char *end; (void)(bytes[n] = (uint8_t)strtoul(hex, &end, 16)), end != hex; hex = end)
        n++;
    return send_bytes(b, bytes, n);
}
static void commands(bench *b, const char *hex) {
    char text[256] = "00 ";
    CHECK(send(b, strcat(text, hex)));
}
static void fill(bench *b, uint8_t byte, int n) {
    uint8_t bytes[1025] = {0x40};
    memset(bytes + 1, byte, (size_t)n);
    CHECK(send_bytes(b, bytes, n + 1));
}
static void go_to(bench *b, int page, int column) {
    uint8_t bytes[] = {0x00, (uint8_t)(0xb0 + page), (uint8_t)(column & 15), (uint8_t)(0x10 + column / 16)};
    CHECK(send_bytes(b, bytes, 4));
}
static void clear(bench *b) {
    for (int page = 0; page < 8; page++) {
        go_to(b, page, 0);
        fill(b, 0, 128);
    }
}

static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}

static bench *supplied(bool is_1306) {
    bench *b = bench_new(&ssd1306, 4);
    bench_volts(b, PIN_VCC, 3.3);
    bench_stimulus(b, STIM_SSD1306, is_1306);
    bench_power(b, true);
    return b;
}
static bench *started(bool is_1306) {
    bench *b = supplied(is_1306);
    wait_ms(b, 200);
    commands(b, INIT);
    clear(b);
    commands(b, "AF");
    wait_ms(b, 120);
    return b;
}

static bool said(const bench *b, const char *text) {
    return strstr(bench_log(b), text) != NULL;
}
static uint8_t pixel(bench *b, int x, int y) {
    return bench_frame(b).pixels[y * W + x];
}
static int count(bench *b) {
    nh_frame f = bench_frame(b);
    CHECK(f.width == W && f.height == H && !f.rgb);
    int n = 0;
    for (int i = 0; i < W * H; i++)
        n += f.pixels[i] != 0;
    return n;
}
/* Exactly one pixel is lit, and it is this one. */
static bool only(bench *b, int x, int y) {
    return count(b) == 1 && pixel(b, x, y) != 0;
}

/* ------------------------------------------------------------------ pictures */

/* The vectors of the facts, each on both controllers. */
static void shows_the_vectors_of_the_facts(bool is_1306) {
    static const struct {
        const char *also, *place, *byte;
        int x, y;
    } vectors[] = {
        {"E3", "00 B0 00 10", "40 01", 0, 0},       {"E3", "00 B7 0F 17", "40 80", 127, 63},
        {"A0 C0", "00 B0 00 10", "40 01", 127, 63}, {"48", "00 B1 00 10", "40 01", 0, 0},
        {"D3 08", "00 B0 00 10", "40 01", 0, 56},
    };
    for (int i = 0; i < 5; i++) {
        bench *b = started(is_1306);
        CHECK(count(b) == 0);
        commands(b, vectors[i].also);
        CHECK(send(b, vectors[i].place) && send(b, vectors[i].byte));
        CHECK(only(b, vectors[i].x, vectors[i].y));
        CHECK(bench_log(b)[0] == 0);
        bench_free(b);
    }
    bench *b = started(is_1306);
    CHECK(send(b, "00 B0 00 10") && send(b, "40 01"));
    commands(b, "C0"); /* turns the picture at once */
    CHECK(only(b, 0, 63));
    commands(b, "C8 A0"); /* only counts for what is written later */
    CHECK(only(b, 0, 0));
    bench_free(b);
    b = started(is_1306);
    commands(b, "DA 02"); /* wrong COM pins spread the lines */
    CHECK(send(b, "00 B0 00 10") && send(b, "40 FF"));
    CHECK(count(b) == 8);
    for (int y = 0; y < 16; y += 2)
        CHECK(pixel(b, 0, y) != 0);
    bench_free(b);
}

/* Writes the number of each memory row into it: bits 0 to 5 in the columns 0 to
 * 5, and a mark in column 6. */
static void number_the_rows(bench *b) {
    for (int page = 0; page < 8; page++) {
        uint8_t bytes[8] = {0x40, 0, 0, 0, 0, 0, 0, 0xff};
        for (int row = 0; row < 8; row++)
            for (int bit = 0; bit < 6; bit++)
                bytes[1 + bit] |= (uint8_t)(((page * 8 + row) >> bit & 1) << row);
        go_to(b, page, 0);
        CHECK(send_bytes(b, bytes, 8));
    }
}
/* Which memory row is shown in row y of the glass, -1 if none. */
static int number_shown(const nh_frame *f, int y) {
    const uint8_t *row = f->pixels + y * W;
    int n = 0;
    for (int bit = 0; bit < 6; bit++)
        n |= (row[bit] != 0) << bit;
    return row[6] ? n : -1;
}

/* COM63 is the top row of this glass. */
static void shows_the_rows_of_the_datasheet(bool is_1306) {
    bench *b = started(is_1306);
    number_the_rows(b);
    for (int i = 0; i < 13; i++) {
        uint8_t set[] = {0x00,
                         0xa8,
                         (uint8_t)(SETTINGS[i].rows - 1),
                         0xd3,
                         (uint8_t)SETTINGS[i].offset,
                         (uint8_t)(0x40 + SETTINGS[i].start_line),
                         SETTINGS[i].from_below ? 0xc8 : 0xc0};
        CHECK(send_bytes(b, set, sizeof set));
        nh_frame f = bench_frame(b);
        for (int com = 0; com < 64; com++)
            CHECK(number_shown(&f, 63 - com) == MEMORY_ROW[com][i]);
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

/* ------------------------------------------------------------- the reference */

/* Port of the reference model of the facts, which was checked against the tables
 * and drawings of both datasheets. */
typedef struct reference {
    uint8_t ram[8][W];
    int mode, c0, c1, p0, p1, column, page, start, offset, mux, da;
    bool remap, reversed, all_on, inverted;
} reference;

static void put(reference *r, uint8_t byte) {
    r->ram[r->page][r->remap ? 127 - r->column : r->column] = byte;
    if (r->mode == 2) {
        r->column++;
    } else if (r->mode == 0) {
        if (r->column++ == r->c1) {
            r->column = r->c0;
            r->page = r->page == r->p1 ? r->p0 : r->page + 1;
        }
    } else if (r->page++ == r->p1) {
        r->page = r->p0;
        r->column = r->column == r->c1 ? r->c0 : r->column + 1;
    }
}
static bool lit(const reference *r, int x, int y) {
    int k = y >> 1, odd = y & 1, a5 = r->da >> 5 & 1, m = r->mux + 1;
    int index = r->da & 0x10 ? 2 * k + (odd ^ a5) : k + 32 * (odd ^ a5), com = 63 - index;
    int row = ((r->reversed ? m - 1 - com : com) + r->offset + 64) % 64;
    if (row >= m)
        return false;
    int ram_row = (row + r->start) % 64;
    bool bit = r->ram[ram_row >> 3][127 - x] >> (ram_row & 7) & 1;
    return r->all_on || bit != r->inverted;
}

static unsigned pick(unsigned *seed, unsigned below) {
    *seed = *seed * 1103515245 + 12345;
    return (*seed >> 16) % below;
}

/* A place and a mode to write in, and a run of bytes that stays inside of what
 * the datasheets describe. */
static void write_somewhere(bench *b, reference *r, unsigned *seed) {
    uint8_t bytes[301] = {0x40};
    int n = 1 + (int)pick(seed, 300);
    r->mode = (int)pick(seed, 3);
    if (r->mode == 2) {
        r->page = (int)pick(seed, 8), r->column = (int)pick(seed, 128);
        uint8_t set[] = {0x00, 0x20, 0x02};
        CHECK(send_bytes(b, set, sizeof set));
        go_to(b, r->page, r->column);
        n = n < 128 - r->column ? n : 128 - r->column;
    } else {
        r->c0 = (int)pick(seed, 128), r->c1 = r->c0 + (int)pick(seed, (unsigned)(128 - r->c0));
        r->p0 = (int)pick(seed, 8), r->p1 = r->p0 + (int)pick(seed, (unsigned)(8 - r->p0));
        r->column = r->c0, r->page = r->p0;
        uint8_t set[] = {0x00,           0x20, (uint8_t)r->mode, 0x21,          (uint8_t)r->c0,
                         (uint8_t)r->c1, 0x22, (uint8_t)r->p0,   (uint8_t)r->p1};
        CHECK(send_bytes(b, set, sizeof set));
    }
    for (int i = 1; i <= n; i++)
        put(r, bytes[i] = (uint8_t)pick(seed, 256));
    CHECK(send_bytes(b, bytes, n + 1));
}

static void change_a_setting(bench *b, reference *r, unsigned *seed) {
    unsigned v = pick(seed, 64);
    uint8_t set[3] = {0x00, 0xe3, 0xe3};
    switch (pick(seed, 8)) {
    case 0:
        r->remap = v & 1, set[1] = (uint8_t)(0xa0 + r->remap);
        break;
    case 1:
        r->all_on = v % 8 == 0, set[1] = (uint8_t)(0xa4 + r->all_on);
        break;
    case 2:
        r->inverted = v & 1, set[1] = (uint8_t)(0xa6 + r->inverted);
        break;
    case 3:
        r->mux = 15 + (int)v % 49, set[1] = 0xa8, set[2] = (uint8_t)r->mux;
        break;
    case 4:
        r->reversed = v & 1, set[1] = r->reversed ? 0xc8 : 0xc0;
        break;
    case 5:
        r->offset = (int)v, set[1] = 0xd3, set[2] = (uint8_t)v;
        break;
    case 6:
        r->da = 0x02 + 0x10 * (int)(v % 4), set[1] = 0xda, set[2] = (uint8_t)r->da;
        break;
    case 7:
        r->start = (int)v, set[1] = (uint8_t)(0x40 + v);
        break;
    }
    CHECK(send_bytes(b, set, 3));
}

static void agrees_with_the_reference(bool is_1306, unsigned seed) {
    bench *b = started(is_1306);
    reference r = {.mode = 2, .c1 = 127, .p1 = 7, .mux = 63, .da = 0x12, .remap = true, .reversed = true};
    for (int round = 0; round < 1500; round++) {
        if (pick(&seed, 3) == 0)
            write_somewhere(b, &r, &seed);
        else
            change_a_setting(b, &r, &seed);
        nh_frame f = bench_frame(b);
        int n = 0;
        for (int i = 0; i < W * H; i++) {
            CHECK((f.pixels[i] != 0) == lit(&r, i % W, i / W));
            n += f.pixels[i] != 0;
        }
        wait_ms(b, 25); /* the current follows with the next frame */
        CHECK_NEAR(bench_load(b, PIN_VCC), 0.18e-3 + 25.6e-3 * n / 8192, 1e-8);
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

/* ------------------------------------------------------------------ commands */

/* Parameters after each command, -1 for prohibited: tables 9-1 of the SSD1306 and
 * 1-1 of the SSD1315. */
static int parameters(bool is_1306, int code) {
    static const struct {
        uint8_t from, to;
        int8_t of_1306, of_1315;
    } list[] = {{0x00, 0x17, 0, 0}, {0x18, 0x1f, 0, -1}, {0x20, 0x20, 1, 1},  {0x21, 0x22, 2, 2}, {0x23, 0x23, 1, 1},
                {0x26, 0x27, 6, 6}, {0x29, 0x2a, 5, 7},  {0x2c, 0x2d, -1, 6}, {0x2e, 0x2f, 0, 0}, {0x40, 0x7f, 0, 0},
                {0x81, 0x81, 1, 1}, {0x8d, 0x8d, 1, 1},  {0xa0, 0xa1, 0, 0},  {0xa3, 0xa3, 2, 2}, {0xa4, 0xa7, 0, 0},
                {0xa8, 0xa8, 1, 1}, {0xad, 0xad, -1, 1}, {0xae, 0xaf, 0, 0},  {0xb0, 0xb7, 0, 0}, {0xc0, 0xc0, 0, 0},
                {0xc8, 0xc8, 0, 0}, {0xd3, 0xd3, 1, 1},  {0xd5, 0xd6, 1, 1},  {0xd9, 0xdb, 1, 1}, {0xe3, 0xe3, 0, 0}};
    for (size_t i = 0; i < sizeof list / sizeof *list; i++)
        if (code >= list[i].from && code <= list[i].to)
            return is_1306 ? list[i].of_1306 : list[i].of_1315;
    return -1;
}

/* Sends a command with n harmless bytes after it, then "display on", which is
 * swallowed if the command still waits for a parameter. */
static bool is_complete_after(bool is_1306, int code, int n, bool *prohibited) {
    bench *b = supplied(is_1306);
    wait_ms(b, 10);
    uint8_t bytes[10] = {0x00, (uint8_t)code};
    memset(bytes + 2, 0x12, (size_t)n); /* valid for most, and a command that does little */
    bytes[2 + n] = 0xaf;
    CHECK(send_bytes(b, bytes, n + 3));
    *prohibited = said(b, "is not a command of the");
    bool on = bench_load(b, PIN_VCC) > 1e-4;
    bench_free(b);
    return on;
}
static void knows_its_commands(bool is_1306) {
    for (int code = 0; code < 256; code++) {
        int want = parameters(is_1306, code);
        bool prohibited = false;
        for (int n = 0; n < want; n++)
            CHECK(!is_complete_after(is_1306, code, n, &prohibited));
        CHECK(is_complete_after(is_1306, code, want < 0 ? 0 : want, &prohibited));
        CHECK(prohibited == (want < 0));
    }
}

/* A command of the old controller in front of "display on" keeps the new one off,
 * because it waits for two more parameters. */
static void falls_into_the_trap_of_the_facts(void) {
    for (int is_1306 = 0; is_1306 < 2; is_1306++) {
        bench *b = supplied(is_1306);
        wait_ms(b, 200);
        CHECK(send(b, "00 AE 29 00 00 07 07 01 AF"));
        CHECK((bench_load(b, PIN_VCC) > 1e-4) == is_1306);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* Each byte in a transfer of its own, as the module's maker does it, also with
 * control bytes in between, and with starts that have no stop before them. */
static void takes_commands_in_pieces(void) {
    bench *b = supplied(false);
    wait_ms(b, 200);
    const char *all = INIT " B0 AF";
    for (int i = 0; all[i]; i += 3) {
        uint8_t bytes[] = {(i / 3) % 2 ? 0x80 : 0x00, (uint8_t)strtoul(all + i, NULL, 16)};
        CHECK(bench_i2c_write(b, PORT_I2C, bytes, 2, i % 2) == 2);
        if (!all[i + 2])
            break;
    }
    clear(b);
    wait_ms(b, 120);
    /* Command and data in one transfer: page 2, column 3, one byte of data,
     * another page, then a stream. */
    CHECK(send(b, "80 B2 80 03 80 10 C0 01 80 B4 C0 02 40 04 08"));
    CHECK(count(b) == 4);
    CHECK(pixel(b, 3, 16) && pixel(b, 4, 33) && pixel(b, 5, 34) && pixel(b, 6, 35));
    CHECK(bench_log(b)[0] == 0);
    CHECK(send(b, "23 E3"));
    CHECK(bench_faults(b) == 1 && said(b, "0x23 as control byte"));
    bench_free(b);
}

static void wraps_in_its_window(void) {
    bench *b = started(false);
    commands(b, "20 00 21 02 7D 22 01 06");
    fill(b, 0, 743);
    CHECK(send(b, "40 01"));
    CHECK(only(b, 125, 48)); /* the last place */
    CHECK(send(b, "40 01"));
    CHECK(count(b) == 2 && pixel(b, 2, 8)); /* the first one again */
    bench_free(b);
    b = started(false);
    commands(b, "20 01 21 02 7D 22 01 06");
    fill(b, 0, 6);
    CHECK(send(b, "40 01"));
    CHECK(only(b, 3, 8));
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

/* ------------------------------------------------------------- on, off, light */

static void needs_its_reset(void) {
    bench *b = supplied(false);
    wait_ms(b, 7.59);
    CHECK(!send(b, "00 E3"));
    CHECK(said(b, "addressed during its reset, which ends 7.6 ms after") && bench_faults(b) == 0);
    wait_ms(b, 0.02);
    CHECK(send(b, "00 E3"));
    bench_free(b);
}

/* The reset values of table 1-1: only the pump and the light are switched on. */
static void starts_as_the_datasheets_say(bool is_1306) {
    bench *b = supplied(is_1306);
    wait_ms(b, 200);
    clear(b);
    number_the_rows(b);
    commands(b, "8D 14 AF");
    wait_ms(b, 100.1);
    CHECK_NEAR(pixel(b, 127 - 6, 0), 255 * sqrt(0x7f / 255.0), 0.51);
    nh_frame f = bench_frame(b);
    for (int y = 0; y < 64; y++) /* turned by 180 degrees */
        for (int bit = 0; bit < 7; bit++)
            CHECK((f.pixels[y * W + 127 - bit] != 0) == (((63 - y) >> bit & 1) || bit == 6));
    /* 107.1 and 104.4 frames a second, seen in 100 steps of 2 frames. The top row
     * is lit in the columns 0 to 6. */
    commands(b, "26 00 06 07 07 00 7F 2F");
    wait_ms(b, 1000 * 200.5 / (is_1306 ? 107.1 : 104.4));
    CHECK(pixel(b, 127 - 106, 0) && !pixel(b, 127 - 107, 0));
    CHECK(pixel(b, 127 - 100, 0) && !pixel(b, 127 - 99, 0));
    commands(b, "2E 20 00 B0 00 10"); /* the window is the whole memory */
    fill(b, 0, 1023);
    CHECK(send(b, "40 01"));
    CHECK(only(b, 0, 7));
    CHECK(send(b, "40 01"));
    CHECK(count(b) == 2 && pixel(b, 127, 63));
    bench_free(b);
}

static void shows_its_picture_after_100_ms(void) {
    bench *b = supplied(false);
    wait_ms(b, 200);
    commands(b, INIT " AF");
    wait_ms(b, 99.9);
    CHECK(count(b) == 0);
    wait_ms(b, 0.2);
    CHECK(count(b) > 3500 && count(b) < 4700); /* nobody has cleared the memory */
    commands(b, "AF");                         /* again: no break */
    CHECK(count(b) > 3500);
    commands(b, "AE");
    CHECK(count(b) == 0);
    commands(b, "AF");
    wait_ms(b, 99.9);
    CHECK(count(b) == 0);
    wait_ms(b, 0.2);
    CHECK(count(b) > 3500); /* the memory survives */
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void stays_dark_without_its_pump(void) {
    bench *b = supplied(false);
    wait_ms(b, 200);
    commands(b, "A5 AF");
    wait_ms(b, 200);
    CHECK(count(b) == 0 && said(b, "display on without its charge pump"));
    CHECK_NEAR(bench_load(b, PIN_VCC), 0.18e-3, 1e-9);
    commands(b, "8D 14"); /* too late */
    wait_ms(b, 200);
    CHECK(count(b) == 0 && said(b, "charge pump enabled while the display is on"));
    commands(b, "AF");
    wait_ms(b, 99.9);
    CHECK(count(b) == 0);
    wait_ms(b, 0.2);
    CHECK(count(b) == W * H);
    commands(b, "8D 14 AF"); /* again: nothing happens */
    CHECK(count(b) == W * H);
    commands(b, "8D 94"); /* another voltage */
    CHECK(count(b) == W * H);
    commands(b, "8D 10"); /* never too late */
    CHECK(count(b) == 0);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void draws_current(void) {
    bench *b = supplied(false);
    CHECK_NEAR(bench_load(b, PIN_VCC), 3e-6, 1e-12);
    wait_ms(b, 200);
    CHECK_NEAR(bench_load(b, PIN_VCC), 3e-6, 1e-12);
    commands(b, INIT " AF A5");
    wait_ms(b, 50);
    CHECK_NEAR(bench_load(b, PIN_VCC), 0.18e-3, 1e-9); /* no picture yet */
    wait_ms(b, 70);
    CHECK_NEAR(bench_load(b, PIN_VCC), 25.78e-3, 1e-8); /* the one figure that is published */
    commands(b, "81 FF");
    wait_ms(b, 12);
    CHECK_NEAR(bench_load(b, PIN_VCC), 0.18e-3 + 25.6e-3 * 255 / 207, 1e-8);
    commands(b, "81 01");
    wait_ms(b, 12);
    CHECK_NEAR(bench_load(b, PIN_VCC), 0.18e-3 + 25.6e-3 / 207, 1e-8);
    CHECK(count(b) == W * H); /* faint is not black */
    commands(b, "AE");
    CHECK_NEAR(bench_load(b, PIN_VCC), 3e-6, 1e-12);
    bench_power(b, false);
    CHECK(bench_load(b, PIN_VCC) == 0);
    bench_free(b);
}

static void is_as_bright_as_its_contrast(void) {
    bench *b = started(true);
    commands(b, "A5");
    int before = 0;
    for (int contrast = 0; contrast < 256; contrast++) {
        uint8_t set[] = {0x00, 0x81, (uint8_t)contrast};
        CHECK(send_bytes(b, set, 3));
        int grey = pixel(b, 64, 32);
        CHECK(contrast ? grey >= before && grey > 0 : grey == 0);
        CHECK_NEAR(grey, 255 * sqrt(contrast / 255.0), 0.51);
        before = grey;
    }
    CHECK(before == 255 && bench_log(b)[0] == 0);
    bench_free(b);
}

static void notes_a_low_supply(void) {
    static const struct {
        bool is_1306;
        const char *pump;
        double volts;
    } cases[] = {{false, "8D 14", 3.0}, {true, "8D 14", 3.3}, {false, "8D 94", 3.6}, {false, "8D 95", 3.8}};
    for (int i = 0; i < 4; i++)
        for (int low = 0; low < 2; low++) {
            bench *b = supplied(cases[i].is_1306);
            wait_ms(b, 200);
            bench_volts(b, PIN_VCC, cases[i].volts - (low ? 0.01 : 0));
            commands(b, cases[i].pump);
            commands(b, "AF");
            wait_ms(b, 120);
            CHECK(said(b, "the charge pump set to") == low && bench_faults(b) == 0);
            CHECK(count(b) > 3500);
            bench_free(b);
        }
}

/* ----------------------------------------------------------------- scrolling */

/* Frames per second: oscillator / (divider x clocks per row x rows). */
static void scrolls_in_time(bool is_1306) {
    static const int frames[2][8] = {{6, 32, 64, 128, 3, 4, 5, 2}, {5, 64, 128, 256, 3, 4, 25, 2}};
    double frame = 1000 * (is_1306 ? (1 + 15 + 50) * 64 / 370e3 : (1 + 15 + 99) * 64 / 688e3);
    for (int code = 0; code < 8; code++) {
        bench *b = started(is_1306);
        go_to(b, 0, 10);
        fill(b, 0x01, 1);
        uint8_t set[] = {0x00, 0x26, 0x00, 0x00, (uint8_t)code, 0x00, 0x00, 0x7f, 0x2f};
        CHECK(send_bytes(b, set, sizeof set));
        nh_time start = bench_now(b);
        while (!only(b, 11, 0)) { /* within the frame that has begun */
            CHECK(only(b, 10, 0) && bench_now(b) - start < (nh_time)(frames[is_1306][code] * frame * NH_MS));
            wait_ms(b, frame / 4);
        }
        wait_ms(b, (frames[is_1306][code] - 0.5) * frame);
        CHECK(only(b, 11, 0));
        wait_ms(b, 0.75 * frame);
        CHECK(only(b, 12, 0));
        wait_ms(b, 5 * frames[is_1306][code] * frame);
        CHECK(only(b, 17, 0));
        CHECK(bench_log(b)[0] == 0);
        bench_free(b);
    }
}

/* One lit pixel in each of the pages 2 and 3, moved by six steps. */
static bench *after_six_steps(bool is_1306, const char *setup, int column) {
    bench *b = started(is_1306);
    for (int page = 2; page < 4; page++) {
        go_to(b, page, column);
        fill(b, 0x01, 1);
    }
    commands(b, setup);
    double frame = is_1306 ? 66 * 64 / 370e3 : 115 * 64 / 688e3;
    wait_ms(b, 6.5 * 2 * frame * 1000);
    commands(b, "2E");
    wait_ms(b, 1000);
    CHECK(count(b) == 2);
    return b;
}

static void scrolls_where_it_is_told(void) {
    bench *b = after_six_steps(false, "26 00 02 07 02 00 7F 2F", 125); /* page 2 to the right, round the edge */
    CHECK(pixel(b, 3, 16) && pixel(b, 125, 24));
    bench_free(b);
    b = after_six_steps(false, "27 00 03 07 03 00 7F 2F", 125); /* page 3 to the left */
    CHECK(pixel(b, 125, 16) && pixel(b, 119, 24));
    bench_free(b);
    b = after_six_steps(false, "27 00 00 07 07 78 7E 2F", 125); /* in columns 120 to 126 */
    CHECK(pixel(b, 126, 16) && pixel(b, 126, 24));
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
    b = after_six_steps(true, "27 00 00 07 07 00 FF 2F", 5); /* the old controller has no columns */
    CHECK(pixel(b, 127, 16) && pixel(b, 127, 24));
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
    b = after_six_steps(false, "29 01 02 07 03 01 00 7F 2F", 10); /* right and down */
    CHECK(pixel(b, 16, 22) && pixel(b, 16, 30));
    bench_free(b);
    b = after_six_steps(false, "2A 00 02 07 03 03 00 7F 2F", 10); /* only down, 3 rows at a time */
    CHECK(pixel(b, 10, 34) && pixel(b, 10, 42));
    bench_free(b);
    b = after_six_steps(false, "A3 00 32 2A 00 02 07 03 28 00 7F 2F", 10); /* by 40 of 50 rows */
    CHECK(pixel(b, 10, (16 + 240) % 50) && pixel(b, 10, (24 + 240) % 50));
    bench_free(b);
    b = after_six_steps(true, "2A 00 02 07 03 01 2F", 10); /* left and down */
    CHECK(pixel(b, 4, 22) && pixel(b, 4, 30));
    bench_free(b);
    /* The last row of rows 14 to 29 goes to the first one, and the rest of the
     * display stays. */
    b = after_six_steps(false, "A3 0E 10 2A 00 02 07 03 03 00 7F 2F", 10);
    CHECK(pixel(b, 10, 14 + (2 + 18) % 16) && pixel(b, 10, 14 + (10 + 18) % 16));
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
    b = after_six_steps(false, "A3 00 10 29 01 02 07 03 03 00 7F 2F", 10); /* rows 0 to 15 are empty */
    CHECK(pixel(b, 16, 16) && pixel(b, 16, 24));
    bench_free(b);
}

static void goes_on_with_the_last_setup(void) {
    bench *b = after_six_steps(false, "26 00 00 07 07 00 7F 27 00 00 07 07 00 7F 2F", 20);
    CHECK(pixel(b, 14, 16) && pixel(b, 14, 24));
    commands(b, "2F"); /* again without a new one */
    wait_ms(b, 6.5 * 2 * 115 * 64 / 688.0);
    CHECK(pixel(b, 8, 16) && pixel(b, 8, 24));
    commands(b, "AE"); /* and not while the display is off */
    wait_ms(b, 1000);
    commands(b, "2E AF");
    wait_ms(b, 120);
    CHECK(pixel(b, 8, 16) && pixel(b, 8, 24));
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void refuses_what_scrolling_forbids(void) {
    static const struct {
        const char *bytes, *text;
    } cases[] = {
        {"00 2F", "never set up"},
        {"00 26 00 03 07 02 00 7F 2F", "pages 3 to 2"},
        {"00 26 00 00 07 07 10 0F 2F", "columns 16 to 15"},
        {"00 A3 01 40", "command 0xa3 with 0x01, 0x40: the display does not have that many rows"},
        {"00 A8 2F A3 00 31", "command 0xa3 with 0x00, 0x31"},
        {"00 A3 00 10 29 01 00 07 07 10 00 7F 2F", "must be less than the 16 rows"},
        {"00 50 A3 00 10 29 01 00 07 07 01 00 7F 2F", "from line 16 on"},
    };
    for (int i = 0; i < 7; i++) {
        bench *b = started(false);
        CHECK(send(b, cases[i].bytes));
        wait_ms(b, 25);
        CHECK(bench_faults(b) == 1 && said(b, cases[i].text));
        go_to(b, 0, 10); /* nothing moves, so writing is allowed */
        fill(b, 0x01, 1);
        wait_ms(b, 1000);
        CHECK(count(b) == 1 && bench_faults(b) == 1);
        bench_free(b);
    }
    static const char *const meanwhile[] = {"40 01", "00 26 00 00 07 07 00 7F", "00 A3 00 08"};
    for (int i = 0; i < 3; i++) {
        bench *b = started(false);
        commands(b, "29 01 00 07 07 20 00 7F 2F");
        CHECK(bench_faults(b) == 0);
        CHECK(send(b, meanwhile[i]));
        CHECK(bench_faults(b) == 1 && said(b, "while the picture scrolls"));
        wait_ms(b, 1000);
        bench_free(b);
    }
}

/* The program of table 1-7: scroll to the left by one column and write the column
 * that has come free. */
static void moves_its_content(void) {
    bench *b = started(false);
    double two_frames = 2 * 115 * 64 / 688.0;
    for (int i = 0; i < 20; i++) {
        commands(b, "2D 00 02 01 05 08 78");
        wait_ms(b, two_frames + 0.01);
        for (int page = 2; page <= 5; page++) {
            go_to(b, page, 0x78);
            fill(b, (uint8_t)(i == 0 ? 1 << page : 0), 1);
        }
    }
    CHECK(count(b) == 4 && bench_log(b)[0] == 0);
    for (int page = 2; page <= 5; page++)
        CHECK(pixel(b, 120 - 19, page * 8 + page));
    commands(b, "2C 00 02 01 05 08 78"); /* back */
    CHECK(pixel(b, 102, 18) && bench_log(b)[0] == 0);
    wait_ms(b, two_frames - 0.01);
    go_to(b, 0, 0);
    fill(b, 0, 1);
    CHECK(said(b, "less than 2 frames after") && bench_faults(b) == 0);
    bench_free(b);
}

/* ---------------------------------------------------------- fading and zooming */

static void fades(void) {
    bench *b = started(false);
    double frame = 115 * 64 / 688.0;
    commands(b, "A5 81 FF 23 21"); /* a step every 16 frames */
    CHECK(pixel(b, 0, 0) == 255);
    int before = 256, changes = 0;
    for (int i = 0; i < 17 * 16; i++) {
        int grey = pixel(b, 0, 0);
        CHECK(grey <= before);
        changes += grey != before;
        before = grey;
        wait_ms(b, frame);
    }
    CHECK(changes == 17 && before == 0);
    CHECK_NEAR(bench_load(b, PIN_VCC), 0.18e-3, 1e-9);
    commands(b, "23 00");
    CHECK(pixel(b, 0, 0) == 255);
    /* Blinking: down in 16 steps of 8 frames, and up again. */
    commands(b, "23 30");
    for (int i = 0; i < 3; i++) {
        wait_ms(b, 128 * frame);
        CHECK(pixel(b, 0, 0) == 0);
        wait_ms(b, 128 * frame);
        CHECK(pixel(b, 0, 0) == 255);
    }
    CHECK(bench_log(b)[0] == 0);
    commands(b, "23 10");
    CHECK(said(b, "command 0x23 0x10") && bench_faults(b) == 0);
    bench_free(b);
}

static void zooms(void) {
    bench *b = started(false);
    number_the_rows(b);
    commands(b, "D6 01");
    nh_frame f = bench_frame(b);
    for (int y = 0; y < 64; y++)
        CHECK(number_shown(&f, y) == y / 2);
    commands(b, "D6 00");
    f = bench_frame(b);
    for (int y = 0; y < 64; y++)
        CHECK(number_shown(&f, y) == y);
    CHECK(bench_log(b)[0] == 0);
    commands(b, "DA 02 D6 01");
    CHECK(said(b, "zoom needs the alternative COM pins"));
    bench_free(b);
}

/* ------------------------------------------------------------- what is wrong */

static void refuses_invalid_settings(void) {
    static const struct {
        const char *bytes, *text;
        int faults;
    } cases[] = {
        {"00 20 03", "command 0x20 with 0x03", 1},
        {"00 A8 0E", "a display has 16 rows at least", 1},
        {"00 DA 10", "only 0x02, 0x12, 0x22 and 0x32 exist", 1},
        {"00 DA 42", "only 0x02, 0x12, 0x22 and 0x32 exist", 1},
        {"00 D9 F0", "neither phase may last 0 clocks", 1},
        {"00 D9 0F", "neither phase may last 0 clocks", 1},
        {"00 20 00 21 05 04", "command 0x21 with 0x05, 0x04: the window ends", 1},
        {"00 20 01 22 03 02", "command 0x22 with 0x03, 0x02: the window ends", 1},
        {"00 2C 00 03 01 02 00 7F", "needs at least 2 columns and a page", 0},
        {"00 2D 00 02 01 03 05 05", "needs at least 2 columns and a page", 0},
        {"00 81 00", "starts at 1", 0},
        {"00 DB 40", "a level that the datasheet does not have", 0},
        {"00 8D 15", "no setting of the charge pump", 0},
        {"00 AD 30", "has a resistor", 0},
        {"00 21 00 7F", "does nothing in page addressing mode", 0},
        {"00 20 00 B0", "only described for page addressing mode", 0},
    };
    for (size_t i = 0; i < sizeof cases / sizeof *cases; i++) {
        bench *b = started(false);
        CHECK(send(b, cases[i].bytes));
        wait_ms(b, 25);
        CHECK(bench_faults(b) == cases[i].faults && said(b, cases[i].text));
        bench_free(b);
    }
    static const char *const fine[] = {"00 8D 14", "00 A8 0F", "00 D9 11", "00 DB 00", "00 DB 10",
                                       "00 DB 20", "00 AD 00", "00 81 01", "00 E3",    "00 20 00 21 05 05 22 07 07"};
    for (size_t i = 0; i < sizeof fine / sizeof *fine; i++) {
        bench *b = started(false);
        CHECK(send(b, fine[i]));
        wait_ms(b, 25);
        CHECK(bench_log(b)[0] == 0);
        bench_free(b);
    }
}

/* What is invalid is forgiven until the display shows a frame with it. */
static void forgives_what_is_corrected(void) {
    static const char *const invalid[] = {"20 03", "20 00 21 05 04", "20 00 22 03 02", "A3 01 40",
                                          "A8 0E", "D9 F0",          "DA 10"};
    static const char *const valid[] = {"20 02", "21 04 05", "22 02 03", "A3 00 40", "A8 3F", "D9 F1", "DA 12"};
    for (int i = 0; i < 7; i++)
        for (int corrected = 0; corrected < 2; corrected++) {
            bench *b = started(false);
            commands(b, invalid[i]);
            wait_ms(b, 5);
            if (corrected)
                commands(b, valid[i]);
            wait_ms(b, 100);
            CHECK(bench_faults(b) == !corrected);
            commands(b, "AE"); /* nor does it matter while the display is off */
            commands(b, invalid[i]);
            wait_ms(b, 1000);
            CHECK(bench_faults(b) == !corrected);
            commands(b, corrected ? valid[i] : "E3");
            commands(b, "AF");
            wait_ms(b, 25);
            CHECK(bench_faults(b) == 2 * !corrected);
            bench_free(b);
        }
}
/* A whole frame of 10.7 ms, not the rest of one that has begun. */
static void judges_whole_frames(void) {
    for (int corrected = 0; corrected < 2; corrected++) {
        bench *b = started(false);
        commands(b, "81 40"); /* a frame begins */
        wait_ms(b, 10);
        commands(b, "A8 0E");
        wait_ms(b, 5);
        CHECK(bench_faults(b) == 0);
        if (corrected)
            commands(b, "A8 3F");
        wait_ms(b, 25);
        CHECK(bench_faults(b) == !corrected);
        bench_free(b);
    }
}

/* The commands of the page mode work in the others too, as u8g2 has them. */
static void takes_a_place_in_any_mode(void) {
    bench *b = started(false);
    commands(b, "20 00 14 05 B3");
    CHECK(send(b, "40 01"));
    CHECK(only(b, 0x45, 24));
    commands(b, "20 02 B1 00 10 21 20 7F"); /* but no window in page mode */
    CHECK(send(b, "40 80"));
    CHECK(count(b) == 2 && pixel(b, 0, 15));
    bench_free(b);
}

static void says_when_a_place_is_unknown(void) {
    bench *b = supplied(false); /* the page after power-up */
    wait_ms(b, 200);
    fill(b, 0, 1);
    CHECK(said(b, "data without setting column and page first"));
    bench_free(b);
    b = started(false); /* after the last column */
    go_to(b, 0, 127);
    fill(b, 0, 1);
    CHECK(bench_log(b)[0] == 0);
    fill(b, 0, 1);
    CHECK(said(b, "data without setting column and page first"));
    bench_free(b);
    static const char *const set[] = {"20 00", "20 00 21 00 7F", "20 00 22 00 07", "20 00 21 00 7F 22 00 07", "20 02"};
    for (int i = 0; i < 5; i++) { /* after a change of the mode */
        b = started(false);
        go_to(b, 0, 0);
        commands(b, set[i]);
        fill(b, 0, 1);
        CHECK(said(b, "data without setting column and page first") == (i < 3) && bench_faults(b) == 0);
        bench_free(b);
    }
}

static void cannot_be_read(void) {
    bench *b = started(false);
    uint8_t byte;
    CHECK(bench_i2c_read(b, PORT_I2C, &byte, 1) == 1);
    CHECK(byte == 0xff && said(b, "read over I2C") && bench_faults(b) == 0);
    bench_free(b);
}

static void forgets_when_it_loses_its_supply(void) {
    bench *b = started(false);
    commands(b, "A5 81"); /* stopped in the middle of a command */
    bench_power(b, false);
    bench_power(b, true);
    wait_ms(b, 200);
    CHECK(count(b) == 0);
    commands(b, "8D 14 AF");
    wait_ms(b, 120);
    CHECK(count(b) > 3500 && count(b) < 4700);
    bench_free(b);
}

int main(void) {
    for (int is_1306 = 0; is_1306 < 2; is_1306++) {
        shows_the_vectors_of_the_facts(is_1306);
        shows_the_rows_of_the_datasheet(is_1306);
        agrees_with_the_reference(is_1306, 7 + (unsigned)is_1306);
        knows_its_commands(is_1306);
        scrolls_in_time(is_1306);
        starts_as_the_datasheets_say(is_1306);
    }
    falls_into_the_trap_of_the_facts();
    takes_commands_in_pieces();
    wraps_in_its_window();
    needs_its_reset();
    shows_its_picture_after_100_ms();
    stays_dark_without_its_pump();
    draws_current();
    is_as_bright_as_its_contrast();
    notes_a_low_supply();
    scrolls_where_it_is_told();
    goes_on_with_the_last_setup();
    refuses_what_scrolling_forbids();
    moves_its_content();
    fades();
    zooms();
    refuses_invalid_settings();
    forgives_what_is_corrected();
    judges_whole_frames();
    takes_a_place_in_any_mode();
    says_when_a_place_is_unknown();
    cannot_be_read();
    forgets_when_it_loses_its_supply();
    return 0;
}
