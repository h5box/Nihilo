/* The driver of push buttons with the contact of the model, which bounces. */
#include "bench.h"
#include "button.h"

extern const nh_model button;

enum { PIN = 7 };

static struct {
    bench *sw;
    hal_mode mode;
    uint32_t start; /* hal_millis() at the beginning */
    bool disturbed; /* the pin has the wrong level */
    uint32_t noise;
} chip;

uint32_t hal_millis(void) {
    return chip.start + (uint32_t)(bench_now(chip.sw) / NH_MS);
}

void hal_pin_mode(hal_pin pin, hal_mode mode) {
    CHECK(pin == PIN);
    chip.mode = mode;
}

bool hal_pin_read(hal_pin pin) {
    CHECK(pin == PIN);
    bool closed = bench_tuned(chip.sw, ELEM_CONTACT_CLOSED) != 0;
    return (closed == (chip.mode == HAL_IN_PULLDOWN)) != chip.disturbed;
}

static uint32_t below(uint32_t n) {
    chip.noise = chip.noise * 1103515245 + 12345;
    return (chip.noise >> 16) % n;
}

static void pass(uint32_t us) {
    bench_run(chip.sw, bench_now(chip.sw) + us * NH_US);
}

/* The loop of main() for a while, a little faster or slower every time. How often did it see
 * a press, and after how many milliseconds the first? */
typedef struct {
    int presses;
    double after;
} seen;
static seen loop(button_state *b, uint32_t ms) {
    seen s = {0, 0};
    nh_time from = bench_now(chip.sw), end = from + ms * NH_MS;
    while (bench_now(chip.sw) < end) {
        if (button_pressed(b) && !s.presses++)
            s.after = (double)(bench_now(chip.sw) - from) / NH_MS;
        pass(500 + below(3000));
    }
    return s;
}

static button_state board(hal_mode mode, double bounce) {
    chip.sw = bench_new(&button, 2);
    chip.start = 0;
    bench_stimulus(chip.sw, STIM_PRESSED, 0);
    bench_stimulus(chip.sw, STIM_BOUNCE, bounce);
    bench_power(chip.sw, true);
    button_state b;
    button_init(&b, PIN, mode);
    CHECK(chip.mode == mode);
    CHECK(loop(&b, 30).presses == 0 && button_held(&b) == 0);
    return b;
}

static void finger(bool down) {
    bench_stimulus(chip.sw, STIM_PRESSED, down);
}

static void every_press_counts_once(void) {
    static const double bounce[] = {0, 0.010, 0.020};
    for (int i = 0; i < 6; i++) {
        double longest = bounce[i % 3];
        button_state b = board(i < 3 ? HAL_IN_PULLUP : HAL_IN_PULLDOWN, longest);
        CHECK(loop(&b, 100).presses == 0);
        for (int k = 0; k < 100; k++) {
            finger(true);
            seen s = loop(&b, 50 + below(200));
            CHECK(s.presses == 1 && s.after >= 20 && s.after < 20 + longest * 1e3 + 8);
            finger(false);
            CHECK(loop(&b, 50 + below(200)).presses == 0);
        }
        bench_free(chip.sw);
    }
}

/* Whoever asks for the time learns nothing about presses, so those are kept. */
static void says_how_long(void) {
    button_state b = board(HAL_IN_PULLUP, 0.010);
    CHECK(button_held(&b) == 0);
    finger(true);
    for (uint32_t ms = 1; ms <= 2000; ms++) {
        pass(1000);
        uint32_t held = button_held(&b);
        CHECK(ms <= 20 ? held == 0 : ms < 32 || (held <= ms && held + 11 >= ms));
    }
    CHECK(button_pressed(&b) && !button_pressed(&b));
    finger(false);
    for (int ms = 0; ms < 32; ms++) {
        pass(1000);
        button_held(&b);
    }
    CHECK(button_held(&b) == 0 && !button_pressed(&b));
    bench_free(chip.sw);
}

/* The level is wrong for almost as long as it takes to count. */
static void disturbances_are_no_presses(void) {
    button_state b = board(HAL_IN_PULLUP, 0);
    int presses = 0;
    for (int down = 0; down < 2; down++) {
        finger(down);
        presses += loop(&b, 100).presses;
        for (int i = 0; i < 20; i++) {
            uint32_t before = button_held(&b);
            chip.disturbed = true;
            for (int ms = 0; ms < 19; ms++) {
                presses += button_pressed(&b);
                pass(1000);
            }
            chip.disturbed = false;
            presses += loop(&b, 30).presses;
            CHECK(down ? button_held(&b) >= before + 49 : button_held(&b) == 0);
        }
    }
    CHECK(presses == 1);
    bench_free(chip.sw);
}

/* A button that something leans on, or that shorted while the power was off, starts nothing, unless the device
 * says that it wants that. */
static void held_while_the_chip_starts(void) {
    for (int counts = 0; counts < 2; counts++) {
        button_state b = board(HAL_IN_PULLDOWN, 0.010);
        finger(true);
        loop(&b, 100);
        button_init(&b, PIN, HAL_IN_PULLDOWN);
        if (counts)
            button_counts_start(&b);
        seen s = loop(&b, 100);
        CHECK(s.presses == counts && (!counts || (s.after >= 20 && s.after < 28)));
        CHECK(counts ? button_held(&b) >= 95 : button_held(&b) == 0);
        finger(false);
        CHECK(loop(&b, 100).presses == 0);
        finger(true);
        CHECK(loop(&b, 100).presses == 1 && button_held(&b) > 60);
        bench_free(chip.sw);
    }
}

/* hal_millis() starts again at 0 after 49 days. */
static void while_the_time_wraps_around(void) {
    button_state b = board(HAL_IN_PULLUP, 0.010);
    chip.start = 0u - 1000;
    CHECK(loop(&b, 970).presses == 0);
    finger(true);
    CHECK(loop(&b, 500).presses == 1);
    uint32_t held = button_held(&b);
    CHECK(held > 480 && held < 510);
    bench_free(chip.sw);
}

int main(void) {
    every_press_counts_once();
    says_how_long();
    disturbances_are_no_presses();
    held_while_the_chip_starts();
    while_the_time_wraps_around();
    return 0;
}
