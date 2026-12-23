/* The driver of the WS2812B with the model at the end of the wire. Pulses here have exactly
 * the lengths that are asked for; how a chip makes them is tested with the chip. */
#include "bench.h"
#include "ws2812b.h"

#include <math.h>

extern const nh_model ws2812b;

enum { OUT = 5, ROOM = 3 * 256 };

static struct {
    bench *lamp;
    double clock; /* 1.022: everything takes 2.2 % longer */
    int spoilt;   /* so many transfers have wrong bits and end with HAL_ELATE */
    int error;    /* all calls are refused with it */
    int transfers;
    uint8_t sent[ROOM]; /* by the last of them */
    size_t n;
} chip;

static void pass(double ns) {
    bench_run(chip.lamp, bench_now(chip.lamp) + (nh_time)(ns * chip.clock * NH_NS));
}

static void send(uint8_t byte, uint32_t zero_ns, uint32_t one_ns, uint32_t period_ns) {
    for (int bit = 7; bit >= 0; bit--) {
        uint32_t high = byte >> bit & 1 ? one_ns : zero_ns;
        bench_wire(chip.lamp, PIN_DIN, NH_HIGH);
        pass(high);
        bench_wire(chip.lamp, PIN_DIN, NH_LOW);
        pass(period_ns - high);
    }
}

int hal_pulses_from(hal_pwm out, uint8_t (*next)(void *state), void *state, size_t n, uint32_t zero_ns, uint32_t one_ns,
                    uint32_t period_ns) {
    CHECK(out == OUT && n <= ROOM);
    if (chip.error)
        return chip.error;
    bench_wire(chip.lamp, PIN_DIN, NH_LOW);
    if (!n)
        return HAL_OK;
    chip.transfers++;
    chip.n = n;
    for (size_t i = 0; i < n; i++) {
        chip.sent[i] = next(state);
        send(chip.spoilt ? 0xaa : chip.sent[i], zero_ns, one_ns, period_ns);
    }
    if (!chip.spoilt)
        return HAL_OK;
    chip.spoilt--;
    return HAL_ELATE;
}

void hal_delay_us(uint32_t us) {
    pass(us * 1e3);
}

static void start(double clock) {
    bench *b = bench_new(&ws2812b, 4);
    bench_volts(b, PIN_VDD, 5);
    bench_power(b, true);
    chip.lamp = b;
    chip.clock = clock;
    chip.spoilt = chip.error = chip.transfers = 0;
    pass(1e6);
}
static void stop(void) {
    CHECK(bench_faults(chip.lamp) == 0);
    bench_free(chip.lamp);
}

static bool shows(int red, int green, int blue) {
    const uint8_t *seen = bench_frame(chip.lamp).pixels;
    return seen[0] == red && seen[1] == green && seen[2] == blue;
}
static void light_changes(void) {
    pass(281e3 / chip.clock);
}

static void shows_the_colour_that_was_asked_for(void) {
    for (int i = -1; i <= 1; i++) {
        start(1 + 0.022 * i);
        CHECK(ws2812b_show(OUT, &(ws2812b_color){200, 100, 1}, 1, 255) == HAL_OK);
        CHECK(shows(0, 0, 0));
        light_changes();
        CHECK(shows(200, 100, 1));
        CHECK(ws2812b_show(OUT, &(ws2812b_color){.blue = 77}, 1, 255) == HAL_OK);
        light_changes();
        CHECK(shows(0, 0, 77));
        CHECK(chip.transfers == 2 && bench_log(chip.lamp)[0] == 0);
        stop();
    }
}

/* The first lamp keeps three bytes and passes on the rest: green, red, blue of each. */
static void sends_a_chain(void) {
    start(1);
    ws2812b_color colors[256];
    for (int i = 0; i < 256; i++)
        colors[i] = (ws2812b_color){(uint8_t)i, (uint8_t)(i * 7), (uint8_t)(255 - i)};
    CHECK(ws2812b_show(OUT, colors, 256, 255) == HAL_OK && chip.n == 3 * 256);
    for (int i = 0; i < 256; i++) {
        const uint8_t *of = chip.sent + 3 * i;
        CHECK(of[0] == (uint8_t)(i * 7) && of[1] == i && of[2] == 255 - i);
    }
    CHECK(ws2812b_show(OUT, colors, 0, 255) == HAL_OK && chip.transfers == 1);
    CHECK(bench_log(chip.lamp)[0] == 0);
    stop();
}

/* Every value at every brightness */
static void dims(void) {
    start(1);
    for (int brightness = 0; brightness < 256; brightness++) {
        ws2812b_color colors[86];
        for (int i = 0; i < 86; i++)
            colors[i] = (ws2812b_color){(uint8_t)(3 * i), (uint8_t)(3 * i + 1), (uint8_t)(3 * i + 2)};
        CHECK(ws2812b_show(OUT, colors, 86, (uint8_t)brightness) == HAL_OK);
        for (int i = 0; i < 86; i++) {
            const uint8_t *of = chip.sent + 3 * i;
            CHECK(of[1] == lround((uint8_t)(3 * i) * brightness / 255.0));
            CHECK(of[0] == lround((uint8_t)(3 * i + 1) * brightness / 255.0));
            CHECK(of[2] == lround((uint8_t)(3 * i + 2) * brightness / 255.0));
        }
        CHECK(colors[10].red == 30);
    }
    ws2812b_show(OUT, &(ws2812b_color){255, 128, 2}, 1, 64);
    light_changes();
    CHECK(shows(64, 32, 1));
    CHECK(bench_log(chip.lamp)[0] == 0);
    stop();
}

/* Two calls right after another, and one after bits that somebody else has left behind */
static void begins_with_a_pause(void) {
    start(0.978);
    CHECK(ws2812b_show(OUT, &(ws2812b_color){1, 2, 3}, 1, 255) == HAL_OK);
    CHECK(ws2812b_show(OUT, &(ws2812b_color){4, 5, 6}, 1, 255) == HAL_OK);
    CHECK(shows(1, 2, 3));
    light_changes();
    CHECK(shows(4, 5, 6));
    send(0xff, 350, 650, 1300);
    CHECK(ws2812b_show(OUT, &(ws2812b_color){7, 8, 9}, 1, 255) == HAL_OK);
    light_changes();
    CHECK(shows(7, 8, 9));
    stop();
}

/* Wrong bits have been sent: it does so again, twice at the most. */
static void tries_again(void) {
    for (int spoilt = 0; spoilt < 5; spoilt++) {
        start(1);
        chip.spoilt = spoilt;
        int e = ws2812b_show(OUT, (ws2812b_color[]){{7, 8, 9}, {1, 2, 3}}, 2, 255);
        light_changes();
        CHECK(e == (spoilt < 3 ? HAL_OK : HAL_ELATE));
        CHECK(spoilt < 3 ? shows(7, 8, 9) : shows(0xaa, 0xaa, 0xaa));
        CHECK(chip.transfers == (spoilt < 3 ? spoilt + 1 : 3));
        stop();
    }
}

static void says_that_the_chip_cannot(void) {
    start(1);
    chip.error = HAL_ERANGE;
    CHECK(ws2812b_show(OUT, &(ws2812b_color){7, 8, 9}, 1, 255) == HAL_ERANGE);
    CHECK(chip.transfers == 0);
    stop();
}

int main(void) {
    shows_the_colour_that_was_asked_for();
    sends_a_chain();
    dims();
    begins_with_a_pause();
    tries_again();
    says_that_the_chip_cannot();
    return 0;
}
