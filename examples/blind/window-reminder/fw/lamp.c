#include "lamp.h"

#include <stdbool.h>

#include "board.h"
#include "hal.h"
#include "ws2812b.h"

/* Chosen so that all colours look about equally bright. At 255 a typical WS2812B-V6 gives 300 mcd red, 800 green and
 * 190 blue (datasheet, page 4): 376 mcd green, 377 yellow, 300 red. */
static const ws2812b_color COLORS[] = {
    [LAMP_OFF] = {0, 0, 0},   [LAMP_GREEN] = {0, 120, 0}, [LAMP_YELLOW] = {150, 64, 0},
    [LAMP_RED] = {255, 0, 0}, [LAMP_BLUE] = {0, 0, 200},  [LAMP_VIOLET] = {160, 0, 160},
};

/* Level of the lamp in the dark: green is 3 mcd then, 0.006 lx at an eye 70 cm away. */
#define NIGHT 3
#define DAY 160

#define FADE_MS 40
#define LOOK_MS 1000
#define DARK_US 4000 /* the lamp takes 0.3 ms to go out, the phototransistor some 1.4 ms at 47 kohm */
#define REFRESH_MS 1000

static uint8_t level = NIGHT, target = NIGHT;
static uint32_t faded, looked, shown_at;
static uint16_t reference; /* what the last look saw with the lamp on */
static bool unsure;        /* the lamp has grown brighter or darker since, and nobody watched the room meanwhile */
static bool recolored;     /* the lamp has another colour since, but the room has been looked at in between */
static ws2812b_color shown;
static lamp_color wanted;

static uint8_t scaled(uint8_t part) {
    uint32_t v = ((uint32_t)part * level + 127) / 255;
    return part && !v ? 1 : (uint8_t)v;
}

static void show(ws2812b_color c) {
    ws2812b_show(BOARD_LAMP, &c, 1, 255);
}

/* Light on the sensor in tenths of a lux of white light: 0.15 uA for each lux, 47 kohm behind it. */
static uint16_t look(void) {
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++) {
        sum += hal_adc_read(BOARD_LIGHT);
        hal_delay_us(50);
    }
    uint32_t mv = (sum / 16) * hal_supply_mv() >> 16;
    return (uint16_t)(mv * 10000 / (15 * (BOARD_RLIGHT_OHMS / 100)));
}

/* Behind its disc in the lid the sensor gets about a tenth of the light on the face of the case, an estimate: a disc of
 * 5 mm that lets half of it through, 5 mm away. 15 lx here are a desk with a good lamp, 0.6 lx a room lit by a screen.
 */
static uint8_t level_for(uint16_t tenths) {
    static const struct {
        uint16_t tenths;
        uint8_t level;
    } CURVE[] = {{6, NIGHT}, {30, 16}, {150, 48}, {600, 80}, {2000, DAY}};
    if (tenths <= CURVE[0].tenths)
        return NIGHT;
    for (unsigned i = 1; i < sizeof CURVE / sizeof *CURVE; i++)
        if (tenths < CURVE[i].tenths) {
            uint32_t span = CURVE[i].tenths - CURVE[i - 1].tenths, in = tenths - CURVE[i - 1].tenths;
            return (uint8_t)(CURVE[i - 1].level + (CURVE[i].level - CURVE[i - 1].level) * in / span);
        }
    return DAY;
}

/* Small differences are noise, and a lamp that stays as it is needs no second look. */
static void aim(uint16_t tenths) {
    uint8_t to = level_for(tenths);
    int apart = to > level ? to - level : level - to;
    target = to <= NIGHT || apart > level / 16 ? to : level;
}

static bool lit(void) {
    return shown.red || shown.green || shown.blue;
}

static void look_with_the_lamp_out(void) {
    if (lit()) {
        shown = COLORS[LAMP_OFF];
        show(shown);
        hal_delay_us(DARK_US);
    }
    aim(look());
}

/* The lamp shines into its own case, so with it on nobody can tell how bright the room is, only that the light has
 * changed. Then, and once after the lamp itself has faded, it goes out for 5 ms: too short to be noticed beside the
 * change that is the reason. */
static void follow_the_light(void) {
    uint16_t seen = look();
    if (!lit() || level <= NIGHT) {
        aim(seen);
        reference = seen;
        return;
    }
    if (level != target)
        return;
    if (recolored) {
        recolored = false;
        reference = seen;
    }
    uint16_t much = reference / 8 + 1;
    if (!unsure && seen + much >= reference && seen <= reference + much)
        return;
    ws2812b_color before = shown;
    look_with_the_lamp_out();
    shown = before;
    show(shown);
    reference = seen;
    unsure = false;
}

void lamp_start(void) {
    show(COLORS[LAMP_OFF]);
    target = level = level_for(look());
}

uint8_t lamp_level(void) {
    return level;
}

void lamp_run(lamp_color want) {
    uint32_t now = hal_millis();
    if (now - looked >= LOOK_MS) {
        looked = now;
        follow_the_light();
    }
    if (now - faded >= FADE_MS && level != target) {
        faded = now;
        int step = (target - level) / 8;
        level = (uint8_t)(level + (step ? step : target > level ? 1 : -1));
        unsure = true;
    }
    if (want != wanted) { /* the best moment for a look: the lamp changes anyway */
        wanted = want;
        recolored = true;
        look_with_the_lamp_out();
    }
    const ws2812b_color *c = &COLORS[want];
    ws2812b_color next = {scaled(c->red), scaled(c->green), scaled(c->blue)};
    if (next.red != shown.red || next.green != shown.green || next.blue != shown.blue || now - shown_at >= REFRESH_MS) {
        shown = next;
        shown_at = now;
        show(shown);
    }
}
