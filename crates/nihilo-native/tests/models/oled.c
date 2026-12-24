/* The driver of the display with the model on the other side of the bus. With an
 * argument it prints a picture instead of checking anything. */
#include "oled.h"
#include "bus.h"
#include "eye.h"
#include "font8x8.h"

#include <stdio.h>
#include <string.h>

extern const nh_model ssd1306;

enum { ADDRESS = 0x3c, W = OLED_WIDTH, H = 8 * OLED_PAGES };

typedef struct picture {
    bool lit[H][W];
} picture;

static bench *connected(bool is_1306) {
    bench *b = bench_new(&ssd1306, 4);
    bench_volts(b, PIN_VCC, 3.3);
    bench_stimulus(b, STIM_SSD1306, is_1306);
    bench_power(b, true);
    bus_new(b, PORT_I2C, ADDRESS);
    return b;
}
static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static bench *started(void) {
    bench *b = connected(false);
    wait_ms(b, 20);
    CHECK(oled_init(0, ADDRESS) == HAL_OK);
    wait_ms(b, 120);
    return b;
}
static double seconds(const bench *b) {
    return (double)bench_now(b) * 1e-12;
}

static picture look(bench *b) {
    picture p;
    nh_frame f = bench_frame(b);
    for (int i = 0; i < W * H; i++)
        p.lit[i / W][i % W] = f.pixels[i] != 0;
    return p;
}
static bool same(const picture *a, const picture *b) {
    return memcmp(a, b, sizeof *a) == 0;
}
static int count(const picture *p) {
    int n = 0;
    for (int i = 0; i < W * H; i++)
        n += p->lit[i / W][i % W];
    return n;
}

static unsigned pick(unsigned *seed, unsigned below) {
    *seed = *seed * 1103515245 + 12345;
    return (*seed >> 16) % below;
}

/* ------------------------------------------------------------------- drawing */

static void prints_all_characters(void) {
    bench *b = started();
    picture want = {0};
    for (int code = 32; code < 128; code++) {
        char text[2] = {(char)code};
        int x = code % 16 * 8, page = code / 16 - 2;
        CHECK(oled_text(0, ADDRESS, (uint8_t)x, (uint8_t)page, 1, text) == HAL_OK);
        for (int i = 0; i < 64; i++)
            want.lit[page * 8 + i / 8][x + i % 8] = FONT[code - 32][i % 8] >> i / 8 & 1;
    }
    picture p = look(b);
    CHECK(same(&p, &want));
    /* What is not in the font becomes a question mark. */
    CHECK(oled_text(0, ADDRESS, 0, 6, 1, "\x01\x1f\x80\xff") == HAL_OK);
    p = look(b);
    for (int i = 0; i < 4 * 64; i++)
        CHECK(p.lit[48 + i / 32][i % 32] == (FONT['?' - 32][i % 8] >> i / 32 & 1));
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

/* Any place and size: what lies inside looks as it does in the corner of an empty
 * display, and nothing else changes. */
static void clips_at_the_edges(void) {
    static bool large[5][96][32][32];
    bench *b = started();
    for (int scale = 1; scale <= 4; scale++)
        for (int c = 0; c < 96; c++) {
            char text[2] = {(char)(32 + c)};
            CHECK(oled_text(0, ADDRESS, 0, 0, (uint8_t)scale, text) == HAL_OK);
            picture p = look(b);
            for (int i = 0; i < 32 * 32; i++)
                large[scale][c][i / 32][i % 32] = p.lit[i / 32][i % 32];
        }
    unsigned seed = 1;
    for (int round = 0; round < 1500; round++) {
        picture want = look(b);
        unsigned x = pick(&seed, 4) ? pick(&seed, 140) : pick(&seed, 256);
        unsigned page = pick(&seed, 4) ? pick(&seed, 10) : pick(&seed, 256);
        unsigned scale = pick(&seed, 7), size = scale < 1 ? 1 : scale > 4 ? 4 : scale;
        char text[8] = "";
        for (unsigned i = 0, n = pick(&seed, 8); i < n; i++)
            text[i] = (char)(32 + pick(&seed, 96));
        CHECK(oled_text(0, ADDRESS, (uint8_t)x, (uint8_t)page, (uint8_t)scale, text) == HAL_OK);
        for (unsigned i = 0; text[i]; i++)
            for (unsigned k = 0; k < 64 * size * size; k++) {
                unsigned to_x = x + 8 * size * i + k % (8 * size), to_y = 8 * page + k / (8 * size);
                if (to_x < W && to_y < H)
                    want.lit[to_y][to_x] = large[size][text[i] - 32][k / (8 * size)][k % (8 * size)];
            }
        picture p = look(b);
        CHECK(same(&p, &want));
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void fills_rectangles(void) {
    bench *b = started();
    unsigned seed = 2;
    for (int round = 0; round < 1500; round++) {
        picture want = look(b);
        unsigned x = pick(&seed, 256), page = pick(&seed, 10), pattern = pick(&seed, 256);
        unsigned width = pick(&seed, 256), pages = pick(&seed, 3) ? pick(&seed, 9) : pick(&seed, 256);
        CHECK(oled_fill(0, ADDRESS, (uint8_t)x, (uint8_t)page, (uint8_t)width, (uint8_t)pages, (uint8_t)pattern) ==
              HAL_OK);
        for (unsigned i = 0; i < W * H; i++)
            if (i % W >= x && i % W < x + width && i / W / 8 >= page && i / W / 8 < page + pages)
                want.lit[i / W][i % W] = pattern >> i / W % 8 & 1;
        picture p = look(b);
        CHECK(same(&p, &want));
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void draws_pictures(void) {
    static uint8_t columns[256 * 256];
    bench *b = started();
    unsigned seed = 4;
    for (int round = 0; round < 1500; round++) {
        picture want = look(b);
        unsigned x = pick(&seed, 256), page = pick(&seed, 10);
        unsigned width = pick(&seed, 256), pages = pick(&seed, 3) ? pick(&seed, 9) : pick(&seed, 256);
        for (unsigned i = 0; i < width * pages; i++)
            columns[i] = (uint8_t)pick(&seed, 256);
        CHECK(oled_draw(0, ADDRESS, (uint8_t)x, (uint8_t)page, (uint8_t)width, (uint8_t)pages, columns) == HAL_OK);
        for (unsigned i = 0; i < W * H; i++) {
            unsigned at = i % W - x, row = i / W / 8 - page;
            if (i % W >= x && at < width && i / W / 8 >= page && row < pages)
                want.lit[i / W][i % W] = columns[row * width + at] >> i / W % 8 & 1;
        }
        picture p = look(b);
        CHECK(same(&p, &want));
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void goes_dark_and_keeps_its_picture(void) {
    bench *b = started();
    CHECK(oled_text(0, ADDRESS, 3, 1, 1, "sentinel") == HAL_OK);
    picture first = look(b);
    CHECK(oled_power(0, ADDRESS, false) == HAL_OK);
    picture p = look(b);
    CHECK(count(&p) == 0 && bench_load(b, PIN_VCC) < 1e-5);
    wait_ms(b, 500);
    CHECK(oled_text(0, ADDRESS, 3, 2, 1, "in the dark") == HAL_OK);
    CHECK(oled_power(0, ADDRESS, true) == HAL_OK);
    wait_ms(b, 50);
    p = look(b);
    CHECK(count(&p) == 0);
    wait_ms(b, 70);
    p = look(b);
    CHECK(count(&p) > count(&first));
    CHECK(oled_fill(0, ADDRESS, 0, 2, W, 1, 0) == HAL_OK);
    p = look(b);
    CHECK(same(&p, &first));
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void sets_the_contrast(void) {
    bench *b = started();
    CHECK(oled_fill(0, ADDRESS, 0, 0, W, OLED_PAGES, 0xff) == HAL_OK);
    CHECK(bench_frame(b).pixels[0] == 230); /* 255 * sqrt(0xcf / 255) */
    CHECK(oled_contrast(0, ADDRESS, 255) == HAL_OK && bench_frame(b).pixels[0] == 255);
    CHECK(oled_contrast(0, ADDRESS, 64) == HAL_OK && bench_frame(b).pixels[0] == 128);
    CHECK(oled_contrast(0, ADDRESS, 0) == HAL_OK && bench_frame(b).pixels[0] == 16);
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

/* ------------------------------------------------------------------ starting */

static void starts_right_after_power_up(void) {
    for (double ms = 0; ms < 12; ms += 0.5)
        for (int hurry = 0; hurry < 2; hurry++) {
            bench *b = connected(false);
            BUS.hurry = hurry * 0.99e-3;
            wait_ms(b, ms);
            double start = seconds(b);
            CHECK(oled_init(0, ADDRESS) == HAL_OK);
            CHECK(seconds(b) - start < 45e-3);
            wait_ms(b, 120);
            picture p = look(b);
            CHECK(count(&p) == 0 && bench_faults(b) == 0);
            CHECK(bench_load(b, PIN_VCC) > 1e-4); /* it is on */
            bench_free(b);
        }
}

static void takes_the_time_it_says(void) {
    for (int is_1306 = 0; is_1306 < 2; is_1306++) {
        bench *b = connected(is_1306);
        wait_ms(b, 20);
        CHECK(oled_init(0, ADDRESS) == HAL_OK);
        CHECK_NEAR(seconds(b) - 20e-3, 30e-3, 1e-3);
        CHECK(BUS.longest <= 64);
        CHECK(bench_log(b)[0] == 0); /* nothing odd for either controller */
        BUS.refused = 2 * BUS.bytes - 1;
        CHECK(oled_init(0, ADDRESS) == HAL_ENACK); /* what would switch it on got lost */
        bench_free(b);
    }
}

static const int BUS_ERRORS[] = {HAL_EBUS, HAL_ETIMEOUT};

/* The processor was reset while something held the data line. The first transfer
 * fails, and frees the bus. */
static void starts_with_a_bus_that_is_held(void) {
    for (int i = 0; i < 2; i++)
        for (int early = 0; early < 2; early++) { /* or the display is in reset, too */
            bench *b = connected(false);
            wait_ms(b, early ? 1 : 20);
            BUS.error = BUS_ERRORS[i];
            BUS.errors = 1;
            CHECK(oled_init(0, ADDRESS) == HAL_OK);
            wait_ms(b, 120);
            CHECK(bench_load(b, PIN_VCC) > 1e-4 && bench_faults(b) == 0);
            bench_free(b);
        }
}

static void gives_up_soon(void) {
    bench *b = started();
    double start = seconds(b);
    CHECK(oled_init(0, ADDRESS + 1) == HAL_ENACK); /* nobody there */
    CHECK(seconds(b) - start < 26e-3);
    start = seconds(b);
    CHECK(oled_text(0, ADDRESS + 1, 0, 0, 4, "gone") == HAL_ENACK);
    CHECK(oled_fill(0, ADDRESS + 1, 0, 0, W, 8, 0) == HAL_ENACK);
    CHECK(oled_contrast(0, ADDRESS + 1, 1) == HAL_ENACK && oled_power(0, ADDRESS + 1, true) == HAL_ENACK);
    CHECK(oled_draw(0, ADDRESS + 1, 0, 0, 1, 1, (const uint8_t[]){1}) == HAL_ENACK);
    CHECK(seconds(b) - start < 1e-3);
    BUS.limit = BUS.longest - 1; /* takes what is short only: no answer may be ignored */
    CHECK(oled_init(0, ADDRESS) == HAL_ENACK);
    BUS.limit = 5;
    CHECK(oled_fill(0, ADDRESS, 0, 0, W, 8, 0) == HAL_ENACK && oled_text(0, ADDRESS, 0, 0, 1, "x") == HAL_ENACK);
    BUS.errors = -1;
    for (int i = 0; i < 2; i++) {
        int e = BUS.error = BUS_ERRORS[i];
        start = seconds(b);
        CHECK(oled_init(0, ADDRESS) == e);
        CHECK(seconds(b) - start < 7e-3); /* 3 ms for each transfer */
        CHECK(oled_text(0, ADDRESS, 0, 0, 4, "gone") == e && oled_fill(0, ADDRESS, 0, 0, W, 8, 0) == e);
        CHECK(oled_contrast(0, ADDRESS, 1) == e);
        CHECK(seconds(b) - start < 16e-3);
    }
    bench_free(b);
}

/* ------------------------------------------------------------- what goes wrong */

static int show_something(void) {
    int e = oled_init(0, ADDRESS);
    if (!e)
        e = oled_text(0, ADDRESS, 3, 1, 1, "sentinel");
    if (!e)
        e = oled_text(0, ADDRESS, 0, 3, 4, "23.5");
    return e;
}

static void send(bench *b, const char *bytes, int n) {
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t *)bytes, n, true) == n);
}

/* Settings that show nothing by themselves: the clock and the precharge make 93.5
 * frames a second, 87.6 with the older controller, seen by scrolling one column
 * every 2 frames; and the window counts in the other modes only. */
static void check_hidden_settings(bench *b, bool is_1306, const picture *want) {
    int steps = is_1306 ? 44 : 47; /* 1.016 s * 93.5 / 2 */
    send(b, "\x00\x26\x00\x00\x07\x07\x00\x7f\x2f", 9);
    wait_ms(b, 1016);
    send(b, "\x00\x2e", 2);
    picture p = look(b), moved;
    for (int i = 0; i < W * H; i++)
        moved.lit[i / W][(i + steps) % W] = want->lit[i / W][i % W];
    CHECK(same(&p, &moved));
    static char all[1025] = "\x40";
    memset(all + 1, 0xff, 1024);
    send(b, "\x00\x20\x00\xb0\x00\x10", 6);
    send(b, all, 1025);
    p = look(b);
    CHECK(count(&p) == W * H);
}

/* A program that starts anew finds the same display as after power-up. */
static void check_clean_start(bench *b, bool is_1306, const picture *want) {
    int faults = bench_faults(b);
    CHECK(show_something() == HAL_OK);
    wait_ms(b, 50);
    picture p = look(b);
    CHECK(count(&p) == 0); /* it was off, and nobody has seen how it was cleared */
    wait_ms(b, 70);
    p = look(b);
    CHECK(same(&p, want));
    CHECK(bench_frame(b).pixels[(24 + 2) * W + 8] == 230); /* top of the 2, at full light */
    wait_ms(b, 3000);
    p = look(b);
    CHECK(same(&p, want)); /* nothing moves or fades */
    check_hidden_settings(b, is_1306, want);
    CHECK(bench_faults(b) == faults);
}
/* The picture, and how many bytes go over the bus for it: the first transfer, all. */
static picture after_power_up(long *first, long *all) {
    bench *b = connected(false);
    wait_ms(b, 20);
    CHECK(show_something() == HAL_OK);
    *first = BUS.longest + 1;
    *all = BUS.bytes;
    wait_ms(b, 120);
    picture p = look(b);
    CHECK(count(&p) > 200);
    bench_free(b);
    return p;
}

static bool is_reset(void) {
    if (setjmp(BUS.reset))
        return true;
    CHECK(show_something() == HAL_OK);
    return false;
}
/* Every byte of the first transfer, which holds all commands with parameters, and
 * some of the others. */
static long next(long byte, long first) {
    return byte + (byte < first + 10 ? 1 : 17);
}
static void survives_a_reset_at_any_byte(void) {
    long first, all;
    picture want = after_power_up(&first, &all);
    for (int is_1306 = 0; is_1306 < 2; is_1306++)
        for (long byte = 0; byte < all; byte = next(byte, first)) {
            bench *b = connected(is_1306);
            wait_ms(b, 20);
            BUS.reset_at = byte;
            CHECK(is_reset());
            BUS.reset_at = -1;
            check_clean_start(b, is_1306, &want);
            bench_free(b);
        }
}

static void survives_a_refused_byte(void) {
    long first, all;
    picture want = after_power_up(&first, &all);
    for (long byte = 0; byte < all; byte = next(byte, first)) {
        bench *b = connected(false);
        wait_ms(b, 20);
        BUS.refused = byte;
        CHECK(show_something() == (byte < first ? HAL_OK : HAL_ENACK)); /* only the start tries again */
        check_clean_start(b, false, &want);
        bench_free(b);
    }
}

/* Somebody else has used the display, for all it can do, and was cut off in the
 * middle of any of these commands. */
static void cleans_up_after_anybody(void) {
    static const char *const jobs[] = {
        "\x20\x01",
        "\x21\x05\x06",
        "\x22\x01\x02",
        "\x23\x20",
        "\x23\x3f",
        "\x26\x01\x01\x07\x05\x01\x7f",
        "\x27\x01\x01\x07\x05\x01\x7f",
        "\x29\x01\x01\x07\x05\x01\x01\x7f",
        "\x2a\x01\x01\x07\x05\x01\x01\x7f",
        "\x2c\x01\x02\x01\x05\x08\x78",
        "\x2d\x01\x02\x01\x05\x08\x78",
        "\x2f",
        "\x55",
        "\x81\x05",
        "\x8d\x10",
        "\xa0",
        "\xa3\x08\x10",
        "\xa5",
        "\xa7",
        "\xa8\x1f",
        "\xad\x30",
        "\xc0",
        "\xd3\x11",
        "\xd5\x9f",
        "\xd6\x01",
        "\xd9\x44",
        "\xda\x22",
        "\xdb\x10",
    };
    enum { JOBS = sizeof jobs / sizeof *jobs };
    long first, all;
    picture want = after_power_up(&first, &all);
    unsigned seed = 3;
    for (int cut = 0; cut < 2 * JOBS; cut++)
        for (size_t length = 1; length <= strlen(jobs[cut / 2]); length++) {
            bool is_1306 = cut & 1;
            bench *b = connected(is_1306);
            wait_ms(b, 20);
            CHECK(show_something() == HAL_OK);
            wait_ms(b, pick(&seed, 200));
            for (int i = 0; i <= 5; i++) {
                const char *job = jobs[i < 5 ? pick(&seed, JOBS) : (unsigned)cut / 2];
                uint8_t bytes[9] = {0x00};
                memcpy(bytes + 1, job, strlen(job));
                int n = 1 + (int)(i < 5 ? strlen(job) : length);
                CHECK(bench_i2c_write(b, PORT_I2C, bytes, n, i < 5) == n);
            }
            wait_ms(b, pick(&seed, 200));
            check_clean_start(b, is_1306, &want);
            bench_free(b);
        }
}

/* ------------------------------------------------------------------ pictures */

/* Two rows in one line of text, without blanks at its end. */
static void print(bench *b) {
    static const char *const halves[] = {" ", "▀", "▄", "█"};
    picture p = look(b);
    for (int y = 0; y < H; y += 2) {
        int end = W;
        while (end > 0 && !p.lit[y][end - 1] && !p.lit[y + 1][end - 1])
            end--;
        for (int x = 0; x < end; x++)
            fputs(halves[p.lit[y][x] | p.lit[y + 1][x] << 1], stdout);
        putchar('\n');
    }
}

static void print_characters(void) {
    bench *b = started();
    for (int row = 0; row < 6; row++) {
        char text[17] = "";
        for (int i = 0; i < 16; i++)
            text[i] = (char)(32 + 16 * row + i);
        CHECK(oled_text(0, ADDRESS, 0, (uint8_t)row, 1, text) == HAL_OK);
    }
    print(b);
    bench_free(b);
}

static void print_sizes(void) {
    bench *b = started();
    CHECK(oled_text(0, ADDRESS, 0, 0, 1, "Nihilo 1") == HAL_OK);
    CHECK(oled_text(0, ADDRESS, 72, 0, 2, "2%$") == HAL_OK);
    CHECK(oled_text(0, ADDRESS, 0, 1, 3, "36Q") == HAL_OK);
    CHECK(oled_text(0, ADDRESS, 72, 2, 2, "&7k") == HAL_OK);
    CHECK(oled_text(0, ADDRESS, 0, 4, 4, "49" OLED_DEGREE "C") == HAL_OK);
    print(b);
    bench_free(b);
}

/* ------------------------------------------------------------------- reading */

/* What the driver writes, in any size and place, the runtime reads again, below each other two different ones. */
static void is_read_as_it_was_written(void) {
    bench *b = started();
    unsigned seed = 3;
    for (int round = 0; round < 1500; round++) {
        char want[64] = "";
        CHECK(oled_fill(0, ADDRESS, 0, 0, W, OLED_PAGES, round % 2 ? 0xff : 0) == HAL_OK);
        for (unsigned page = 0, lines = 0; lines < 2; lines++) {
            unsigned scale = 1 + pick(&seed, 4), most = W / (8 * scale), length = 1 + pick(&seed, most);
            char text[17] = "";
            for (unsigned i = 0; i < length; i++)
                text[i] = (char)(32 + pick(&seed, 96));
            /* An underscore just above a bright area is a part of that. */
            for (unsigned i = 0; round % 2 && i < length; i++)
                text[i] = text[i] == '_' ? '-' : text[i];
            /* Alone on a display an apostrophe is a comma. */
            if (strspn(text, " .,'`") == length)
                text[0] = 'a';
            /* Nobody sees where a space at an end begins. */
            text[0] = text[0] == ' ' ? 'a' : text[0];
            text[length - 1] = text[length - 1] == ' ' ? 'z' : text[length - 1];
            unsigned x = pick(&seed, W - 8 * scale * length + scale);
            page += pick(&seed, 4 - scale + 1);
            CHECK(oled_text(0, ADDRESS, (uint8_t)x, (uint8_t)page, (uint8_t)scale, text) == HAL_OK);
            page = 4;
            if (lines)
                strcat(want, "\n");
            for (unsigned i = 0; i < length; i++)
                strncat(want, text[i] == 0x7f ? "\xc2\xb0" : (char[]){text[i], 0}, 2);
        }
        nh_frame f = bench_frame(b);
        const char *read = nh_read_picture(&f, ssd1306.font);
        if (strcmp(read, want))
            printf("round %d: `%s` and not `%s`\n", round, read, want);
        CHECK(!strcmp(read, want));
    }
    bench_free(b);
}

int main(int argc, char **argv) {
    if (argc > 1) {
        if (strcmp(argv[1], "characters") == 0)
            print_characters();
        else
            print_sizes();
        return 0;
    }
    prints_all_characters();
    clips_at_the_edges();
    is_read_as_it_was_written();
    fills_rectangles();
    draws_pictures();
    goes_dark_and_keeps_its_picture();
    sets_the_contrast();
    starts_right_after_power_up();
    takes_the_time_it_says();
    starts_with_a_bus_that_is_held();
    gives_up_soon();
    survives_a_reset_at_any_byte();
    survives_a_refused_byte();
    cleans_up_after_anybody();
    return 0;
}
