#include "buzzer.h"

enum { LOUDEST = 500 }; /* 1/1000 of a period */

void buzzer_init(buzzer_state *b, hal_pwm out) {
    b->out = out;
    buzzer_stop(b);
}

void buzzer_play(buzzer_state *b, const buzzer_note *notes, size_t n) {
    b->next = notes;
    b->left = n;
    b->until = hal_millis();
    buzzer_update(b);
}

bool buzzer_update(buzzer_state *b) {
    if (!b->next)
        return false;
    uint32_t now = hal_millis();
    if ((int32_t)(now - b->until) < 0)
        return true;
    while (b->left) {
        const buzzer_note *note = b->next++;
        b->left--;
        b->until += note->ms;
        if ((int32_t)(now - b->until) < 0) {
            hal_pwm_set(b->out, note->hertz, LOUDEST);
            return true;
        }
    }
    buzzer_stop(b);
    return false;
}

void buzzer_stop(buzzer_state *b) {
    b->next = NULL;
    hal_pwm_set(b->out, 0, 0);
}
