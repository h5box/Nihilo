#include "screen.h"

#include "board.h"
#include "glyphs.h"
#include "hal.h"
#include "oled.h"

#define AGAIN_MS 2000
/* A display that has been struck by a spark can lose its settings or its picture and still answer. Starting it anew
 * makes it dark for 0.1 s, so that is done seldom. */
#define RENEW_MS 600000
#define REDRAW_MS 10000

static bool present, drawn;
static uint32_t started, redrawn;
static screen_content last;
static uint8_t half[4][128]; /* the lower half of the picture */

static void plot(int x, int y, const uint8_t *columns, int width, int stride, int pages) {
    for (int i = 0; i < width; i++)
        for (int p = 0; p < pages; p++)
            for (int bit = 0; bit < 8; bit++) {
                int row = y + 8 * p + bit, column = x + i;
                if (columns[p * stride + i] >> bit & 1 && column < 128 && row < 32)
                    half[row / 8][column] |= (uint8_t)(1 << (row & 7));
            }
}

static int digit(int x, int index) {
    plot(x, 0, NUM[index], NUM_WIDTH[index], NUM_COLUMNS, 3);
    return x + NUM_WIDTH[index];
}

static int number(int x, int value) {
    if (value >= 100)
        x = digit(x, value / 100);
    if (value >= 10)
        x = digit(x, value / 10 % 10);
    return digit(x, value % 10);
}

static int letters(int x, const char *text) {
    static const char KNOWN[] = ASCII12_CHARS;
    for (; *text; text++, x += 6)
        for (int i = 0; KNOWN[i]; i++)
            if (KNOWN[i] == *text)
                plot(x, 21, ASCII12[i], 6, 6, 2);
    return x;
}

static int words(int x, const uint8_t *text, int n) {
    for (int i = 0; i < n; i++, x += 12)
        plot(x, 21, HAN12[text[i]], 12, 12, 2);
    return x;
}
#define WORDS(x, ...) words(x, (const uint8_t[]){__VA_ARGS__}, sizeof((uint8_t[]){__VA_ARGS__}))

static void climate(const screen_content *c) {
    int x = 0;
    if (!c->climate)
        return;
    int t = c->tenths_celsius;
    if (t < 0) {
        x = digit(x, NUM_MINUS);
        t = -t;
    }
    x = digit(number(x, t / 10), NUM_DOT);
    digit(digit(x, t % 10), NUM_DEGREE);
    int wide = NUM_WIDTH[NUM_PERCENT] + 13 * (c->percent >= 100 ? 3 : c->percent >= 10 ? 2 : 1);
    digit(number(128 - wide, c->percent), NUM_PERCENT);
}

static void line_of_words(const screen_content *c) {
    if (c->mode == SCREEN_BROKEN) {
        WORDS(34, S_4E0D, S_662F, S_7A7A, S_6C14, S_597D); /* bu shi kong qi hao: it is not that the air is good */
        return;
    }
    letters(0, "CO2");
    if (c->mode == SCREEN_NUMBERS)
        letters(20, "ppm");
    int x = 128;
    if (c->minutes_dark) { /* deng mie .. fen: lamp out, so many minutes */
        char n[3] = {(char)('0' + c->minutes_dark / 10), (char)('0' + c->minutes_dark % 10), 0};
        x = WORDS(68, S_706F, S_706D);
        x = letters(x, c->minutes_dark >= 10 ? n : n + 1);
        WORDS(x, S_5206);
    } else if (!c->climate) {
        WORDS(68, S_6E29, S_6E7F, S_574F, S_4E86); /* wen shi huai le: temperature and humidity are broken */
    } else if (c->mode == SCREEN_NUMBERS) {
        if (c->air == AIR_GOOD)
            WORDS(92, S_7A7A, S_6C14, S_597D); /* kong qi hao: good air */
        else if (c->air == AIR_OPEN)
            WORDS(80, S_8BE5, S_5F00, S_7A97, S_4E86); /* gai kai chuang le: time to open the window */
        else
            letters(WORDS(86, S_5FEB, S_5F00, S_7A97), "!"); /* kuai kai chuang: open it quickly */
    }
}

/* Only what is beside the words is wiped, for the same words come again every 10 s and must not flicker. */
static int wipe_beside(int half_width) {
    int margin = 64 - half_width;
    if (margin <= 0)
        return HAL_OK;
    int e = oled_fill(BOARD_SCREEN, BOARD_OLED_ADDRESS, 0, 0, (uint8_t)margin, 4, 0);
    return e ? e : oled_fill(BOARD_SCREEN, BOARD_OLED_ADDRESS, (uint8_t)(128 - margin), 0, (uint8_t)margin, 4, 0);
}

static int draw_top(const screen_content *c) {
    if (c->mode == SCREEN_NUMBERS) {
        char text[5];
        int n = 0;
        uint16_t v = c->ppm > 9999 ? 9999 : c->ppm;
        for (uint16_t unit = 1000; unit; unit /= 10)
            if (v >= unit || unit == 1)
                text[n++] = (char)('0' + v / unit % 10);
        text[n] = 0;
        int e = wipe_beside(16 * n);
        return e ? e : oled_text(BOARD_SCREEN, BOARD_OLED_ADDRESS, (uint8_t)(64 - 16 * n), 0, 4, text);
    }
    static const uint8_t PREPARING[] = {L_51C6, L_5907, L_4E2D}, BROKEN[] = {L_4F20, L_611F, L_5668, L_574F, L_4E86};
    bool broken = c->mode == SCREEN_BROKEN;
    const uint8_t *text = broken ? BROKEN : PREPARING;
    int n = broken ? 5 : 3;
    int e = wipe_beside(12 * n);
    if (!e) /* the words are 3 pages high */
        e = oled_fill(BOARD_SCREEN, BOARD_OLED_ADDRESS, 0, 3, 128, 1, 0);
    for (int i = 0; i < n && !e; i++)
        e = oled_draw(BOARD_SCREEN, BOARD_OLED_ADDRESS, (uint8_t)(64 - 12 * n + 24 * i), 0, 24, 3, HAN24[text[i]]);
    return e;
}

static int draw_bottom(const screen_content *c) {
    for (int p = 0; p < 4; p++)
        for (int x = 0; x < 128; x++)
            half[p][x] = 0;
    climate(c);
    line_of_words(c);
    int e = oled_draw(BOARD_SCREEN, BOARD_OLED_ADDRESS, 0, 4, 128, 4, half[0]);
    if (!e && !c->climate)
        e = oled_text(BOARD_SCREEN, BOARD_OLED_ADDRESS, 0, 4, 2, "--.- --%");
    return e;
}

void screen_start(void) {
    present = oled_init(BOARD_SCREEN, BOARD_OLED_ADDRESS) == HAL_OK;
    drawn = false;
    started = hal_millis();
}

void screen_show(const screen_content *now) {
    uint32_t age = hal_millis() - started;
    if ((!present && age >= AGAIN_MS) || age >= RENEW_MS)
        screen_start();
    if (!present)
        return;
    if (!drawn || hal_millis() - redrawn >= REDRAW_MS) {
        drawn = false;
        redrawn = hal_millis();
    }
    int e = HAL_OK;
    if (!drawn || now->brightness != last.brightness)
        e = oled_contrast(BOARD_SCREEN, BOARD_OLED_ADDRESS, now->brightness);
    if (!e && (!drawn || now->mode != last.mode || (now->mode == SCREEN_NUMBERS && now->ppm != last.ppm)))
        e = draw_top(now);
    if (!e && (!drawn || now->mode != last.mode || now->air != last.air || now->climate != last.climate ||
               now->tenths_celsius != last.tenths_celsius || now->percent != last.percent ||
               now->minutes_dark != last.minutes_dark))
        e = draw_bottom(now);
    present = e == HAL_OK;
    drawn = present;
    last = *now;
}
