/* joint_beat.h - one time for two chips, by a wire on which the one that leads puts a pulse for each beat. It knows no
 * pin and no clock; the main loop of a board asks as often as it can:
 *
 *     due = joint_beat_due(&beat, hal_micros(), hal_pin_read(IN));   a beat is now
 *     hal_pin_write(OUT, joint_beat_line(&beat, hal_micros()));
 *
 * The one that follows beats as soon as it sees the edge. Without the wire it goes on by its own clock and says so
 * (`alone`); when the wire comes back it approaches by a hundredth of a period with each beat, so that no joint sees a
 * step. Beats are numbered, and the number 0 has a longer pulse: from then on both count alike. */
#ifndef JOINT_BEAT_H
#define JOINT_BEAT_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    uint32_t period_us;
    bool leads;
    /* For the one that follows: no pulse has come for a while, or not when it should. */
    bool alone;
    uint8_t number; /* of the last beat, 0 to 255 and then again */

    uint32_t last;
    bool begun, line, looked;
    uint8_t missed;
} joint_beat;

/* The period should be 400 us at least, for a loop that asks every 10 us. */
void joint_beat_init(joint_beat *b, uint32_t period_us, bool leads);
/* `now` in microseconds that wrap around; `line` is what the other one puts out, and means nothing to the one that
 * leads. */
bool joint_beat_due(joint_beat *b, uint32_t now, bool line);
/* Microseconds until the next one, for whoever has something to do in between. */
uint32_t joint_beat_left(const joint_beat *b, uint32_t now);
/* The level to put out, also by the one that follows, so that the other one can see that it lives. */
bool joint_beat_line(const joint_beat *b, uint32_t now);

#endif
