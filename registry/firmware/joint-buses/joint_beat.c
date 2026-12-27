#include "joint_beat.h"

/* After so many beats without a pulse the wire is said to be broken. */
enum { MISSED = 3 };

void joint_beat_init(joint_beat *b, uint32_t period_us, bool leads) {
    *b = (joint_beat){.period_us = period_us, .leads = leads, .alone = !leads, .number = 255};
}

static bool beats(joint_beat *b, uint32_t at) {
    b->last = at;
    b->number++;
    b->looked = false;
    return true;
}

/* In step, how far from the beat of the pulse an own one may lie and still be the same. */
static int32_t margin(const joint_beat *b) {
    return (int32_t)(b->period_us / 40);
}

/* A pulse has begun. True: it is the beat. */
static bool follow(joint_beat *b, uint32_t now) {
    const uint32_t since = now - b->last;
    const bool before = since > b->period_us / 2; /* the own beat that belongs to it */
    const int32_t off = before ? (int32_t)(since - b->period_us) : (int32_t)since, most = (int32_t)(b->period_us / 100);
    /* Whoever is alone comes near by small steps first. */
    const int32_t near = b->alone ? most : margin(b);
    if (off <= near && off >= -near) {
        b->alone = false;
        b->missed = 0;
        if (before)
            return beats(b, now);
        b->last = now;
    } else if (b->alone) {
        b->last += (uint32_t)(off > most ? most : off < -most ? -most : off);
    }
    return false;
}

bool joint_beat_due(joint_beat *b, uint32_t now, bool line) {
    if (!b->begun) {
        b->begun = true;
        b->line = line;
        return beats(b, now);
    }
    const bool rises = line && !b->line;
    b->line = line;
    if (!b->leads) {
        if (rises && follow(b, now))
            return true;
        /* In the middle of a period only the pulse of number 0 is still there. */
        if (!b->looked && now - b->last >= b->period_us / 2 && now - b->last < b->period_us) {
            b->looked = true;
            if (!b->alone && line)
                b->number = 0;
        }
    }
    const uint32_t wait = b->period_us + (b->leads || b->alone ? 0 : (uint32_t)margin(b));
    if (now - b->last < wait)
        return false;
    if (!b->leads && !b->alone && ++b->missed >= MISSED)
        b->alone = true;
    /* Whoever was kept from asking does not make up for the beats that are over. */
    return beats(b, now - b->last >= 2 * b->period_us ? now : b->last + b->period_us);
}

uint32_t joint_beat_left(const joint_beat *b, uint32_t now) {
    return now - b->last < b->period_us ? b->period_us - (now - b->last) : 0;
}

bool joint_beat_line(const joint_beat *b, uint32_t now) {
    return b->begun && now - b->last < b->period_us / 4 * (b->number == 0 ? 3 : 1);
}
