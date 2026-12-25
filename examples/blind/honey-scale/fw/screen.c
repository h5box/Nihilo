#include "screen.h"

#include "board.h"
#include "face.h"
#include "hal.h"
#include "mem.h"
#include "oled.h"

#define CELLS 4
#define UNIT_X (CELLS * FACE_DIGIT_WIDTH) /* 116: 12 columns are left for the g */
#define MARGIN 4                          /* of 10 letters, 120 columns */
#define MINUS 10
#define BLANK 11
#define RETRY_MS 300
#define ASSURE_MS 1000

static const char *text; /* NULL: the number */
static int32_t number;

static bool present;
static uint32_t tried, assured;
static uint8_t cleared;                           /* pages that are empty since the last change of the picture */
static uint8_t glass[CELLS + 1], goal[CELLS + 1]; /* digits that are there, and that shall be */
static uint8_t at, column, page;                  /* how far the text has come */

static void restart(void) {
    cleared = 0;
    at = column = page = 0;
    memset(glass, BLANK, sizeof glass);
    memset(goal, BLANK, sizeof goal);
}

void screen_number(int32_t value) {
    if (text)
        restart();
    text = NULL;
    number = value < -999 ? -999 : value > 9999 ? 9999 : value;
}

void screen_text(const char *lines) {
    if (text == lines)
        return;
    text = lines;
    restart();
}

static void check(int result) {
    if (result != HAL_OK)
        present = false;
}

/* Pulled out, or upset by a spark: it starts again, and so does the picture. */
static void look_for_display(void) {
    tried = hal_millis();
    present = oled_init(BOARD_BUS, BOARD_OLED_ADDRESS) == HAL_OK;
    restart();
    cleared = OLED_PAGES;
}

static void split(int32_t value) {
    bool negative = value < 0;
    uint32_t v = negative ? -(uint32_t)value : (uint32_t)value;
    memset(goal, BLANK, CELLS);
    int i = CELLS;
    do {
        goal[--i] = (uint8_t)(v % 10);
        v /= 10;
    } while (v && i);
    if (negative && i)
        goal[--i] = MINUS;
    goal[CELLS] = 0; /* the g */
}

static uint8_t letter_index(char c) {
    static const char letters[] = FACE_LETTERS;
    uint8_t i = 0;
    while (letters[i] && letters[i] != c)
        i++;
    return letters[i] ? i : 0;
}

/* Every bit of a half byte twice. */
static uint8_t stretch(uint8_t nibble) {
    uint8_t out = 0;
    for (int i = 0; i < 4; i++)
        if (nibble & 1 << i)
            out |= (uint8_t)(3 << 2 * i);
    return out;
}

static void draw_large(uint8_t x, uint8_t top, const uint8_t *glyph) {
    uint8_t row[2 * FACE_LETTER_WIDTH];
    for (uint8_t p = 0; p < 4; p++) {
        for (uint8_t c = 0; c < FACE_LETTER_WIDTH; c++) {
            uint8_t b = glyph[p / 2 * FACE_LETTER_WIDTH + c];
            row[2 * c] = row[2 * c + 1] = stretch(p & 1 ? b >> 4 : b & 15);
        }
        check(oled_draw(BOARD_BUS, BOARD_OLED_ADDRESS, x, top + p, sizeof row, 1, row));
    }
}

static bool step_text(void) {
    while (text[at]) {
        bool large = false;
        /* The mark stands at the head of the line. */
        const char *line = text + at;
        while (line > text && line[-1] != '\n')
            line--;
        large = *line == '\1';
        char c = text[at++];
        if (c == '\1')
            continue;
        if (c == '\n') {
            page += large ? 4 : 2;
            column = 0;
            continue;
        }
        uint8_t width = large ? 2 * FACE_LETTER_WIDTH : FACE_LETTER_WIDTH;
        uint8_t x = (uint8_t)(MARGIN + column++ * width);
        if (c == ' ')
            continue;
        const uint8_t *glyph = face_letter[letter_index(c)];
        if (large)
            draw_large(x, page, glyph);
        else
            check(oled_draw(BOARD_BUS, BOARD_OLED_ADDRESS, x, page, FACE_LETTER_WIDTH, 2, glyph));
        return true;
    }
    return false;
}

static bool step_number(void) {
    if (!memcmp(glass, goal, sizeof glass))
        split(number); /* the next one only when the last stands there whole */
    for (uint8_t i = 0; i <= CELLS; i++) {
        if (glass[i] == goal[i])
            continue;
        glass[i] = goal[i];
        uint8_t x = (uint8_t)(i * FACE_DIGIT_WIDTH);
        if (i == CELLS)
            check(oled_draw(BOARD_BUS, BOARD_OLED_ADDRESS, UNIT_X, 5, FACE_LETTER_WIDTH, 2,
                            face_letter[letter_index('g')]));
        else if (goal[i] == BLANK)
            check(oled_fill(BOARD_BUS, BOARD_OLED_ADDRESS, x, 0, FACE_DIGIT_WIDTH, OLED_PAGES, 0));
        else
            check(oled_draw(BOARD_BUS, BOARD_OLED_ADDRESS, x, 0, FACE_DIGIT_WIDTH, OLED_PAGES, face_digit[goal[i]]));
        return true;
    }
    return false;
}

bool screen_step(void) {
    if (!present) {
        if (tried && hal_millis() - tried < RETRY_MS)
            return false;
        look_for_display();
        return true;
    }
    if (cleared < OLED_PAGES) {
        check(oled_fill(BOARD_BUS, BOARD_OLED_ADDRESS, 0, cleared, OLED_WIDTH, 2, 0));
        cleared += 2;
        return true;
    }
    if (text ? step_text() : step_number())
        return true;
    if (hal_millis() - assured >= ASSURE_MS) {
        assured = hal_millis();
        check(oled_power(BOARD_BUS, BOARD_OLED_ADDRESS, true));
    }
    return false;
}
