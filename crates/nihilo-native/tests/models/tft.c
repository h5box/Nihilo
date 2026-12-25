/* A colour screen and its driver against "ST7789V", version 1.3, and "ST7735S", version 2.1: what the commands do,
 * when they may come, and where a pixel lands for each way to turn the picture. */
#include "tft.h"
#include "hal_spi.h"
#include "pins.h"

#include <string.h>

extern const nh_model GLASS_MODEL;

static bench *B;

/* The controller of SPI: whole words for what is long, and bit by bit for the rest, as whoever moves the pins. */
int hal_spi_init(hal_spi bus, uint32_t hertz, int mode) {
    (void)bus;
    CHECK(mode == 0 && hertz <= 15150000);
    bench_wire(B, PIN_SCL, NH_LOW);
    return HAL_OK;
}
void hal_spi_exchange(hal_spi bus, hal_pin select, const uint8_t *out, uint8_t *in, size_t n) {
    (void)bus;
    CHECK(select == PIN_CS && in == NULL);
    bench_wire(B, PIN_CS, NH_LOW);
    for (size_t i = 0; i < n; i++) {
        if (n > 8)
            bench_spi(B, PORT_SPI, out[i], 8);
        for (int bit = 7; n <= 8 && bit >= 0; bit--) {
            bench_wire(B, PIN_SDA, out[i] >> bit & 1 ? NH_HIGH : NH_LOW);
            bench_wire(B, PIN_SCL, NH_HIGH);
            bench_wire(B, PIN_SCL, NH_LOW);
        }
    }
    bench_wire(B, PIN_CS, NH_HIGH);
}

static void wait_ms(double ms) {
    bench_run(B, bench_now(B) + (nh_time)(ms * (double)NH_MS));
}
static void send(uint8_t command, const char *data, size_t n) {
    hal_pin_write(PIN_RS, false);
    hal_spi_exchange((hal_spi){0}, PIN_CS, &command, NULL, 1);
    hal_pin_write(PIN_RS, true);
    hal_spi_exchange((hal_spi){0}, PIN_CS, (const uint8_t *)data, NULL, n);
}

static bench *supplied(void) {
    B = bench_new(&GLASS_MODEL, 13);
    bench_volts(B, PIN_VDD, 3.3);
    bench_wire(B, PIN_CS, NH_HIGH);
    bench_wire(B, PIN_RESET, NH_HIGH);
    bench_amps(B, ELEMENT_EYE, 2e-3);
    bench_power(B, true);
    pins_of(B, 0, 0);
    return B;
}
static tft started(uint8_t turned) {
    tft t = {.cs = PIN_CS, .rs = PIN_RS, .reset = PIN_RESET, .glass = &GLASS, .turned = turned};
    supplied();
    CHECK(tft_init(&t) == HAL_OK);
    CHECK(bench_log(B)[0] == 0);
    return t;
}

static uint32_t pixel(int x, int y) {
    nh_frame f = bench_frame(B);
    CHECK(f.width == GLASS.columns && f.height == GLASS.rows && f.rgb);
    const uint8_t *c = f.pixels + 3 * (y * f.width + x);
    return (uint32_t)(c[0] << 16 | c[1] << 8 | c[2]);
}
static int count(uint32_t color) {
    nh_frame f = bench_frame(B);
    int n = 0;
    for (int i = 0; i < f.width * f.height; i++) {
        const uint8_t *c = f.pixels + 3 * i;
        n += (uint32_t)(c[0] << 16 | c[1] << 8 | c[2]) == color;
    }
    return n;
}
static bool said(const char *text) {
    return strstr(bench_log(B), text) != NULL;
}

/* After the start all of the glass is black, and then each corner of the picture is where it belongs. Turned
 * clockwise by a quarter, its upper left corner is at the upper right of the glass. */
static void lands_where_it_belongs(void) {
    const int right = GLASS.columns - 1, below = GLASS.rows - 1;
    const int corner[4][2] = {{0, 0}, {right, 0}, {right, below}, {0, below}};
    for (uint8_t turned = 0; turned < 4; turned++) {
        tft t = started(turned);
        CHECK(t.width == (turned & 1 ? GLASS.rows : GLASS.columns));
        CHECK(t.height == (turned & 1 ? GLASS.columns : GLASS.rows));
        CHECK(count(0) == GLASS.columns * GLASS.rows);
        tft_fill(&t, 0, 0, 1, 1, TFT_RED);
        tft_fill(&t, t.width - 1, 0, 1, 1, TFT_GREEN);
        tft_fill(&t, t.width - 1, t.height - 1, 1, 1, TFT_BLUE);
        tft_fill(&t, -5, t.height - 1, 6, 9, TFT_WHITE);
        static const uint32_t COLORS[4] = {0xff0000, 0x00ff00, 0x0000ff, 0xffffff};
        for (int i = 0; i < 4; i++) {
            const int *at = corner[(i + turned) & 3];
            CHECK(pixel(at[0], at[1]) == COLORS[i]);
            CHECK(count(COLORS[i]) == 1);
        }
        CHECK(bench_log(B)[0] == 0);
        bench_free(B);
    }
}

/* The letter F of the font, by hand: a stroke of two at the left, bars at the top. */
static void writes(void) {
    tft t = started(0);
    tft_text(&t, 8, 16, 1, TFT_WHITE, TFT_BLUE, "F");
    CHECK(count(0xffffff) + count(0x0000ff) == 64);
    CHECK(pixel(8, 16) == 0xffffff && pixel(15, 23) == 0x0000ff);
    int once = count(0xffffff);
    CHECK(once > 12 && once < 40);
    tft_fill(&t, 0, 0, t.width, t.height, TFT_BLACK);
    tft_text(&t, 8, 16, 3, TFT_WHITE, TFT_BLUE, "F");
    CHECK(count(0xffffff) == 9 * once);
    /* What does not fit whole is left out: 8 of its characters fit into 80 pixels, 2 too many are given. */
    tft_fill(&t, 0, 0, t.width, t.height, TFT_BLACK);
    tft_text(&t, t.width - 20, 0, 1, TFT_WHITE, TFT_BLUE, "FFF");
    CHECK(count(0xffffff) == 2 * once);
    tft_text(&t, 0, t.height - 7, 1, TFT_WHITE, TFT_BLUE, "F");
    CHECK(count(0xffffff) == 2 * once);

    static const uint16_t PIXELS[6] = {TFT_RED, TFT_GREEN, TFT_BLUE, TFT_WHITE, TFT_BLACK, TFT_RED};
    CHECK(tft_draw(&t, 30, 40, 3, 2, PIXELS) == HAL_OK);
    CHECK(pixel(30, 40) == 0xff0000 && pixel(32, 40) == 0x0000ff && pixel(30, 41) == 0xffffff &&
          pixel(32, 41) == 0xff0000);
    CHECK(tft_draw(&t, t.width - 2, 40, 3, 2, PIXELS) == HAL_ERANGE);

    tft_power(&t, false);
    CHECK(count(0) == GLASS.columns * GLASS.rows);
    CHECK_NEAR(bench_tuned(B, ELEM_SELF_AMPS), 20e-6, 1e-9);
    tft_power(&t, true);
    CHECK(pixel(30, 40) == 0xff0000);
    CHECK_NEAR(bench_tuned(B, ELEM_SELF_AMPS), GLASS_AMPS, 1e-9);
    CHECK(bench_log(B)[0] == 0);

    /* A quarter of the light is half as bright, and none is dark. */
    bench_amps(B, ELEMENT_EYE, 0.5e-3);
    CHECK(pixel(30, 40) == 0x800000);
    bench_amps(B, ELEMENT_EYE, 0);
    CHECK(count(0) == GLASS.columns * GLASS.rows);
    bench_free(B);
}

/* Formats of pixels, tables of COLMOD: 4, 5-6-5 and 6 bits. The window begins anew at its end. */
static void takes_all_formats(void) {
    tft t = started(0);
    char window[4] = {0, (char)GLASS.left, 0, (char)(GLASS.left + 1)};
    send(0x2a, window, 4);
    window[1] = window[3] = (char)GLASS.top;
    send(0x2b, window, 4);
    send(0x3a, "\x53", 1);
    send(0x2c, "\xf0\x00\x0f", 3);
    CHECK(pixel(0, 0) == 0xff0000 && pixel(1, 0) == 0x0000ff);
    send(0x3a, "\x66", 1);
    send(0x2c, "\x00\xfc\x00\xfc\x00\xfc\xfc\xfc\xfc", 9);
    CHECK(pixel(0, 0) == 0xffffff && pixel(1, 0) == 0xff00ff);
    CHECK(count(0) == GLASS.columns * GLASS.rows - 2);
    /* The parameters of a command may come one by one, with CS high between them. */
    send(0x3a, "", 0);
    hal_spi_exchange(t.bus, PIN_CS, (const uint8_t[]){0x55}, NULL, 1);
    send(0x2c, "\x07\xe0", 2);
    CHECK(pixel(0, 0) == 0x00ff00);
    /* Inverted, and red for blue. */
    send(0x20, "", 0);
    CHECK(pixel(0, 0) == 0xff00ff);
    CHECK(bench_log(B)[0] == 0);
    bench_free(B);
}

static void tells_what_is_wrong(void) {
    supplied();
    CHECK(count(0) == GLASS.columns * GLASS.rows);
    wait_ms(1);
    send(0x11, "", 0);
    CHECK(said("too early"));
    wait_ms(10);
    CHECK(bench_faults(B) == 1);
    send(0x11, "", 0);
    CHECK(said("SLPOUT comes less than 120 ms after"));
    bench_free(B);

    /* Without a picture its memory is noise, not black. */
    supplied();
    wait_ms(125);
    send(0x11, "", 0);
    wait_ms(125);
    send(0x29, "", 0);
    CHECK(count(0) < 100);
    send(0x2a, "\0\5\0\4", 4);
    CHECK(said("CASET ends at 4, before it begins at 5"));
    CHECK(bench_faults(B) == 1);
    /* 3 us are no reset, 20 us are one. */
    bench_wire(B, PIN_RESET, NH_LOW);
    wait_ms(0.003);
    bench_wire(B, PIN_RESET, NH_HIGH);
    CHECK(said("less than 5 us") && count(0) < 100);
    bench_wire(B, PIN_RESET, NH_LOW);
    wait_ms(0.02);
    bench_wire(B, PIN_RESET, NH_HIGH);
    CHECK(count(0) == GLASS.columns * GLASS.rows);
    CHECK(bench_faults(B) == 1);
    bench_free(B);
}

int main(void) {
    lands_where_it_belongs();
    writes();
    takes_all_formats();
    tells_what_is_wrong();
    return 0;
}
