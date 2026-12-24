/* A wheel of colours on eight lamps. The button turns it by one lamp, with a tune, and the
 * console takes a colour such as ff8000 for all of them. Whatever is new lights up slowly. */
#include "board.h"
#include "button.h"
#include "buzzer.h"
#include "hal.h"
#include "ws2812b.h"

enum { LAMPS = 8, BRIGHTEST = 100, FRAME_MS = 20, BRIGHTER = 10 };

static const ws2812b_color WHEEL[LAMPS] = {{255, 0, 0},   {255, 96, 0}, {160, 160, 0}, {0, 255, 0},
                                           {0, 160, 160}, {0, 0, 255},  {160, 0, 160}, {90, 91, 92}};
static const buzzer_note TUNE[] = {{BUZZER_E(7), 100}, {0, 30}, {BUZZER_G(7), 120}};

static ws2812b_color colors[LAMPS];
static uint8_t brightness; /* on its way to BRIGHTEST */
static buzzer_state buzzer;

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void turn_to(uint32_t steps) {
    for (uint32_t i = 0; i < LAMPS; i++)
        colors[i] = WHEEL[(i + steps) % LAMPS];
    brightness = 0;
}

static void turn(void) {
    static uint32_t steps;
    char digit[] = {(char)('0' + ++steps % 10), '\n', 0};
    turn_to(steps);
    buzzer_play(&buzzer, TUNE, sizeof TUNE / sizeof *TUNE);
    say("turned by ");
    say(digit);
}

/* One more frame while the colours light up. */
static void light(uint32_t now) {
    static uint32_t next;
    if (brightness == BRIGHTEST || (int32_t)(now - next) < 0)
        return;
    next = now + FRAME_MS;
    brightness += BRIGHTER;
    if (ws2812b_show(BOARD_STRIP, colors, LAMPS, brightness))
        say("ERR lamps\n");
}

static int digit(char c) {
    return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : -1;
}

static bool equal(const char *a, const char *b) {
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}

static void obey(const char *line) {
    if (equal(line, "version")) {
        say(BOARD_NAME " " BOARD_VERSION "\n");
        return;
    }
    uint32_t rgb = 0;
    bool good = true;
    int n = 0;
    for (; line[n]; n++) {
        good &= digit(line[n]) >= 0;
        rgb = rgb << 4 | (digit(line[n]) & 15);
    }
    good &= n == 6;
    say(good ? "all " : "? ");
    say(line);
    say("\n");
    if (!good)
        return;
    for (int i = 0; i < LAMPS; i++)
        colors[i] = (ws2812b_color){(uint8_t)(rgb >> 16), (uint8_t)(rgb >> 8), (uint8_t)rgb};
    brightness = 0;
}

static void listen(void) {
    static char line[12];
    static uint8_t length;
    for (int c; (c = hal_uart_get(BOARD_SERIAL)) >= 0;) {
        if (c != '\n' && length < sizeof line - 1) {
            line[length++] = (char)c;
            continue;
        }
        line[length] = 0;
        length = 0;
        obey(line);
    }
}

int main(void) {
    button_state button;
    button_init(&button, BOARD_BUTTON, HAL_IN_PULLUP);
    buzzer_init(&buzzer, BOARD_TONE);
    hal_uart_init(BOARD_SERIAL, 115200);
    turn_to(0);
    for (;;) {
        if (button_pressed(&button))
            turn();
        buzzer_update(&buzzer);
        listen();
        light(hal_millis());
        hal_idle();
    }
}
