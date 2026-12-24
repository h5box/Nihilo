/* The driver of sounders, with a clock and an output that this program plays. */
#include "bench.h"
#include "buzzer.h"

enum { OUT = 3, ROOM = 64 };

static struct {
    uint32_t now;
    uint32_t hertz, duty; /* at this moment */
    int changes;
    struct {
        uint32_t at, hertz;
    } heard[ROOM];
} chip;

uint32_t hal_millis(void) {
    return chip.now;
}

void hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t duty) {
    CHECK(out == OUT);
    if (hertz != chip.hertz && chip.changes < ROOM) {
        chip.heard[chip.changes].at = chip.now;
        chip.heard[chip.changes++].hertz = hertz;
    }
    chip.hertz = hertz;
    chip.duty = duty;
}

static const buzzer_note TUNE[] = {{2637, 120}, {0, 40}, {3136, 200}, {2794, 1}, {2637, 100}};
enum { NOTES = 5, LENGTH = 461 };

/* A sounder that has been left on */
static buzzer_state board(uint32_t now) {
    chip.now = now;
    chip.hertz = 1000;
    chip.duty = 500;
    buzzer_state b;
    buzzer_init(&b, OUT);
    CHECK(chip.hertz == 0 && !buzzer_update(&b));
    chip.changes = 0;
    return b;
}

static void silence(void) {
    CHECK(chip.hertz == 0 && chip.duty == 0);
}

/* Every note at its time, for as long as it says, and then nothing any more */
static void plays_a_tune(void) {
    uint32_t starts[] = {5, 0u - 200}; /* the clock starts again at 0 in between */
    for (int i = 0; i < 2; i++) {
        buzzer_state b = board(starts[i]);
        buzzer_play(&b, TUNE, NOTES);
        for (uint32_t ms = 0; ms < LENGTH; ms++, chip.now++) {
            CHECK(buzzer_update(&b));
            CHECK(chip.duty == 500);
        }
        CHECK(!buzzer_update(&b) && !buzzer_update(&b));
        silence();
        CHECK(chip.changes == NOTES + 1);
        for (uint32_t n = 0, at = starts[i]; n < NOTES; at += TUNE[n++].ms)
            CHECK(chip.heard[n].hertz == TUNE[n].hertz && chip.heard[n].at == at);
    }
}

/* The loop of main() takes its time, but the tune ends when it should. What nobody has come
 * by for is left out. */
static void keeps_time(void) {
    buzzer_state b = board(0);
    buzzer_play(&b, TUNE, NOTES);
    chip.now = 90;
    CHECK(buzzer_update(&b) && chip.hertz == 2637);
    chip.now = 170; /* 10 ms late, and nobody has heard the rest */
    CHECK(buzzer_update(&b) && chip.hertz == 3136);
    chip.now = 362;
    CHECK(buzzer_update(&b) && chip.hertz == 2637 && chip.changes == 3);
    chip.now = LENGTH - 1;
    CHECK(buzzer_update(&b));
    chip.now = LENGTH;
    CHECK(!buzzer_update(&b));
    silence();

    buzzer_play(&b, TUNE, NOTES);
    chip.now += 1000;
    CHECK(!buzzer_update(&b));
    silence();
}

static void begins_and_ends_when_told(void) {
    buzzer_state b = board(0);
    buzzer_play(&b, TUNE, NOTES);
    chip.now += 50;
    buzzer_play(&b, &(buzzer_note){440, 10}, 1); /* in place of the tune */
    CHECK(chip.hertz == 440);
    chip.now += 9;
    CHECK(buzzer_update(&b));
    chip.now += 1;
    CHECK(!buzzer_update(&b));
    silence();
    buzzer_play(&b, TUNE, NOTES);
    buzzer_stop(&b);
    silence();
    chip.now += 1;
    CHECK(!buzzer_update(&b));
    buzzer_play(&b, TUNE, 0);
    CHECK(!buzzer_update(&b));
    silence();
}

static void knows_the_notes(void) {
    static const uint16_t octave_4[] = {262, 277, 294, 311, 330, 349, 370, 392, 415, 440, 466, 494};
    const uint16_t of[] = {BUZZER_C(4),  BUZZER_CS(4), BUZZER_D(4),  BUZZER_DS(4), BUZZER_E(4),  BUZZER_F(4),
                           BUZZER_FS(4), BUZZER_G(4),  BUZZER_GS(4), BUZZER_A(4),  BUZZER_AS(4), BUZZER_B(4)};
    for (int i = 0; i < 12; i++)
        CHECK(of[i] == octave_4[i]);
    CHECK(BUZZER_C(0) == 16 && BUZZER_A(0) == 28 && BUZZER_E(7) == 2637 && BUZZER_C(8) == 4186 && BUZZER_B(8) == 7902);
}

int main(void) {
    plays_a_tune();
    keeps_time();
    begins_and_ends_when_told();
    knows_the_notes();
    return 0;
}
