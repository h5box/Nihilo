/* story.c - what comes from outside: stimuli, the steps of a scenario, letters
 * for terminals; and what is expected of the device. */
#include "core.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* A display is looked at so often while somebody expects something of it. */
#define LOOK (10 * NH_MS)

/* ------------------------------------------------------------- stimuli */

double nh_ramp_at(const nh_ramp *r, nh_time t) {
    if (t >= r->end) {
        return r->to;
    }
    return r->from + (r->to - r->from) * ((double)(t - r->start) / (double)(r->end - r->start));
}

/* What the stimulus is or would be without a pulse on top. */
static const nh_ramp *base_of(nh_device *d, int knob) {
    const nh_knob *k = nh_knob_at(d, knob);
    return k->follows ? &d->ambient : &k->base;
}

double nh_knob_now(nh_device *d, int knob) {
    const nh_knob *k = nh_knob_at(d, knob);
    return k->pulse_end != NH_NEVER ? k->pulse : nh_ramp_at(base_of(d, knob), nh_time_of(d));
}

/* The model hears of a moving value every millisecond and at its end. */
static nh_time next_tick(const nh_device *d, const nh_ramp *r) {
    if (r->end <= d->now) {
        return NH_NEVER;
    }
    nh_time tick = r->start + ((d->now - r->start) / NH_MS + 1) * NH_MS;
    return tick < r->end ? tick : r->end;
}

/* Circuit elements and model learn where a stimulus is and where it goes. */
static void show(nh_device *d, int knob) {
    const nh_knob_info *info = &nh_knobs[knob];
    nh_knob *k = nh_knob_at(d, knob);
    nh_circuit *c = nh_circuit_at(d);
    const nh_ramp *base = base_of(d, knob);
    bool moves = k->pulse_end == NH_NEVER && base->end > d->now;
    double value = nh_knob_now(d, knob);
    for (int i = info->first_bind; i < info->first_bind + info->binds; i++) {
        nh_circuit_param(c, d->now, nh_binds[i], value, d->now, false);
        nh_talk_param(d, nh_binds[i]);
        if (moves) {
            nh_circuit_param(c, d->now, nh_binds[i], base->to, base->end, false);
        }
    }
    if (info->binds) {
        nh_disturbed(d);
    }
    k->tick = moves ? next_tick(d, base) : NH_NEVER;
    nh_turn(d, knob, value);
}

static void set_ramp(nh_ramp *r, double from, double to, nh_time start, nh_time length) {
    r->from = from;
    r->to = to;
    r->start = start;
    r->end = start + length;
}

static void set(nh_device *d, int knob, double value, nh_time over) {
    nh_knob *k = nh_knob_at(d, knob);
    double from = nh_ramp_at(base_of(d, knob), d->now);
    k->follows = false;
    set_ramp(&k->base, from, value, d->now, over);
    if (k->pulse_end == NH_NEVER) {
        show(d, knob);
    }
}

static void pulse(nh_device *d, int knob, double value, nh_time hold) {
    nh_knob *k = nh_knob_at(d, knob);
    k->pulse = value;
    k->pulse_end = d->now + hold;
    show(d, knob);
}

static void warm(nh_device *d, double celsius, nh_time over) {
    set_ramp(&d->ambient, nh_ramp_at(&d->ambient, d->now), celsius, d->now, over);
    nh_circuit_ambient(nh_circuit_at(d), d->now, celsius, d->ambient.end);
    nh_disturbed(d);
    for (int i = 0; i < nh_board.knobs; i++) {
        const nh_knob *k = nh_knob_at(d, i);
        if (k->follows && k->pulse_end == NH_NEVER) {
            show(d, i);
        }
    }
}

/* --------------------------------------------------------------- the story */

/* A value that stays what it is and one that moves are no jolt. What the air does nobody answers at once. */
static void note_deed(nh_device *d, const nh_step *s) {
    bool stays = s->act == NH_SET && nh_ramp_at(base_of(d, s->index), d->now) == s->value;
    bool jolts = s->act == NH_PULSE || s->act == NH_PARAM || (s->act == NH_SET && !s->span && !stays);
    if (s->act != NH_AMBIENT) {
        nh_note_event(d, d->now, jolts ? NH_JOLTED : NH_ASKED, (uint64_t)s->act << 32 | (uint32_t)s->index);
    }
}

void nh_do(nh_device *d, const nh_step *s, const uint8_t *text) {
    note_deed(d, s);
    switch ((nh_deed_kind)s->act) {
    case NH_SET:
        set(d, s->index, s->value, s->span);
        break;
    case NH_PULSE:
        pulse(d, s->index, s->value, s->span);
        break;
    case NH_AMBIENT:
        warm(d, s->value, s->span);
        break;
    case NH_SEND:
        nh_type(d, s->index, text, s->length);
        break;
    case NH_PARAM:
        nh_circuit_param(nh_circuit_at(d), d->now, s->index, s->value, d->now, false);
        nh_talk_param(d, s->index);
        nh_disturbed(d);
        break;
    case NH_HANG: {
        const char *why;
        if (!nh_break(d, s->index, NH_HANGS, &why)) {
            char words[120];
            snprintf(words, sizeof words, "the scenario lets its program hang, but %s", why);
            nh_write_line(d, d->now, s->index, true, words, strlen(words));
        }
        break;
    }
    }
    nh_story_next(d);
}

/* False when there are no more steps. */
static bool next_step(const nh_device *d, nh_step *s) {
    const nh_tape *steps = nh_tape_at(d, NH_STEPS);
    size_t place = d->steps_done * sizeof *s;
    if (place >= steps->length) {
        return false;
    }
    memcpy(s, steps->bytes + place, sizeof *s);
    return true;
}

static bool letter_at(const nh_device *d, size_t place, nh_letter *l) {
    const nh_tape *link = nh_tape_at(d, NH_LINK);
    if (place >= link->length) {
        return false;
    }
    memcpy(l, link->bytes + place, sizeof *l);
    return true;
}

static bool wave_at(const nh_device *d, nh_wave *w) {
    const nh_tape *air = nh_tape_at(d, NH_AIR);
    if (!air->length) {
        return false;
    }
    memcpy(w, air->bytes, sizeof *w);
    return true;
}

static nh_time sooner(nh_time a, nh_time b) {
    return a < b ? a : b;
}

void nh_story_next(nh_device *d) {
    nh_time t = NH_NEVER;
    nh_step s;
    nh_letter l;
    nh_wave w;
    for (int i = 0; i < nh_board.knobs; i++) {
        const nh_knob *k = nh_knob_at(d, i);
        t = sooner(t, sooner(k->pulse_end, k->tick));
    }
    t = next_step(d, &s) ? sooner(t, s.at) : t;
    t = letter_at(d, 0, &l) ? sooner(t, l.at) : t;
    t = wave_at(d, &w) ? sooner(t, w.at) : t;
    d->due[NH_STORY] = t;
    nh_others_next(d);
}

/* A pulse ends or a value has moved on; false when no stimulus has to do with
 * the present moment. */
static bool turn_due(nh_device *d) {
    for (int i = 0; i < nh_board.knobs; i++) {
        nh_knob *k = nh_knob_at(d, i);
        if (k->pulse_end == d->now) {
            k->pulse_end = NH_NEVER;
            nh_note_event(d, d->now, NH_JOLTED, (uint64_t)NH_PULSE << 32 | (uint32_t)i);
            show(d, i);
            return true;
        }
        if (k->tick == d->now) {
            k->tick = next_tick(d, base_of(d, i));
            nh_turn(d, i, nh_knob_now(d, i));
            return true;
        }
    }
    return false;
}

static void deliver_letters(nh_device *d) {
    size_t read = 0;
    for (nh_letter l; letter_at(d, read, &l) && l.at == d->now; read += sizeof l) {
        uint8_t byte = (uint8_t)l.byte;
        nh_type(d, l.part, &byte, 1);
    }
    nh_cut(nh_tape_at(d, NH_LINK), 0, read);
    nh_story_next(d);
}

/* Everybody who hears it may answer, so it is off the tape before. */
static void deliver_wave(nh_device *d, const nh_wave *w) {
    uint8_t bytes[NH_RADIO_BYTES];
    nh_tape *air = nh_tape_at(d, NH_AIR);
    memcpy(bytes, air->bytes + sizeof *w, w->length);
    nh_cut(air, 0, sizeof *w + w->length);
    for (int part = 0; part < nh_board.parts; part++) {
        if (part != w->from) {
            nh_radio_comes(d, part, bytes, w->length);
        }
    }
    nh_story_next(d);
}

void nh_story_due(nh_device *d) {
    nh_step s;
    nh_wave w;
    if (turn_due(d)) {
        nh_story_next(d);
    } else if (next_step(d, &s) && s.at == d->now) {
        d->steps_done++;
        nh_saw_it(d, NH_STORY, NH_SAW_STEP, 0, (int)d->steps_done - 1);
        nh_do(d, &s, nh_tape_at(d, NH_TEXTS)->bytes + s.text);
    } else if (wave_at(d, &w) && w.at == d->now) {
        deliver_wave(d, &w);
    } else {
        deliver_letters(d);
    }
}

/* ------------------------------------------------------------ expectations */

static nh_check *check_at(const nh_device *d, size_t i) {
    return (nh_check *)(void *)nh_tape_at(d, NH_CHECKS)->bytes + i;
}

static size_t check_count(const nh_device *d) {
    return nh_tape_at(d, NH_CHECKS)->length / sizeof(nh_check);
}

static bool is_text(const nh_check *k) {
    return k->kind == NH_RECEIVED || k->kind == NH_NEVER_RECEIVED || k->kind == NH_STAYS;
}
static const nh_font *font_of(int part) {
    return nh_parts[part].model ? nh_parts[part].model->font : NULL;
}
/* What a terminal receives is judged letter by letter; what stands on a display somebody has to look for. */
static bool comes_by_itself(const nh_check *k) {
    return is_text(k) && !font_of(k->index);
}

void nh_check_next(nh_device *d) {
    d->due[NH_CLOSE] = NH_NEVER;
    d->due[NH_OPEN] = d->next_look;
    for (size_t i = 0; i < check_count(d); i++) {
        const nh_check *k = check_at(d, i);
        if (k->state == NH_WAITING && !comes_by_itself(k)) {
            d->due[NH_OPEN] = sooner(d->due[NH_OPEN], k->from);
        }
        if (k->state == NH_WATCHING) {
            d->due[NH_CLOSE] = sooner(d->due[NH_CLOSE], k->to);
        }
    }
    nh_others_next(d);
}

static void decide(nh_device *d, nh_check *k) {
    k->state = NH_DECIDED;
    k->at = nh_time_of(d);
}

/* Running totals of the circuit; low and high hold them as they were when
 * counting began. */
static void totals(nh_device *d, const nh_check *k, double *first, double *second) {
    const nh_circuit *c = nh_circuit_at(d);
    *second = 0;
    if (k->kind == NH_AMPS) {
        *first = nh_circuit_coulombs(c, d->now, k->index);
    } else {
        nh_circuit_count(c, k->index, first, second);
    }
}

static double heat_of(nh_device *d, int part) {
    return nh_circuit_joules(nh_circuit_at(d), d->now, part) - nh_shaft_work(d, part);
}

/* `a`: the longest time without a rest so far, as far as it lies in the window, in ps. `b`: whether there was a rest.
 */
static void busy_until(nh_check *k, nh_time since, nh_time end) {
    since = since > k->from ? since : k->from;
    k->a = fmax(k->a, end > since ? (double)(end - since) : 0);
}
void nh_check_busy(nh_device *d, int part, nh_time since, nh_time end, bool rests) {
    for (size_t i = 0; i < check_count(d); i++) {
        nh_check *k = check_at(d, i);
        if (k->kind == NH_BUSY && k->index == part && k->state == NH_WATCHING) {
            busy_until(k, since, end);
            k->b = fmax(k->b, rests);
        }
    }
}

static void add_totals(nh_device *d, nh_check *k) {
    if (k->kind == NH_BUSY) {
        nh_time since = nh_core_restless(d, nh_parts[k->index].core);
        busy_until(k, since < d->now ? since : d->now, d->now);
        return;
    }
    if (k->kind == NH_WARMTH) {
        k->joules += heat_of(d, k->index);
        return;
    }
    double first, second;
    totals(d, k, &first, &second);
    k->a += first - k->low;
    k->b += second - k->high;
}

/* Where the circuit has forgotten its totals that is where counting begins again. */
static void count_from_here(nh_device *d, nh_check *k) {
    if (k->kind == NH_BUSY) {
        k->b = fmax(k->b, nh_core_rested(d, nh_parts[k->index].core));
    } else if (k->kind == NH_WARMTH) {
        k->joules -= heat_of(d, k->index);
    } else {
        totals(d, k, &k->low, &k->high);
    }
}

/* What the model has told, else what the mean heat of the window comes to if it goes on for good. */
static void settle_warmth(const nh_device *d, nh_check *k) {
    if (k->a > k->b && k->high >= 0 && d->now > k->from) {
        double watts = k->joules / ((double)(d->now - k->from) / (double)NH_S);
        k->a = k->b = k->low + k->high * fmax(watts, 0);
    }
}

void nh_check_warmth(nh_device *d, int part, double celsius) {
    for (size_t i = 0; i < check_count(d); i++) {
        nh_check *k = check_at(d, i);
        if (k->kind == NH_WARMTH && k->index == part && k->state == NH_WATCHING) {
            k->a = fmin(k->a, celsius);
            k->b = fmax(k->b, celsius);
        }
    }
}

static int free_window(const nh_device *d) {
    bool taken[NH_WINDOWS] = {false};
    int slot = 0;
    for (size_t i = 0; i < check_count(d); i++) {
        const nh_check *k = check_at(d, i);
        if (k->kind == NH_VOLTS && k->state == NH_WATCHING) {
            taken[k->slot] = true;
        }
    }
    while (slot < NH_WINDOWS && taken[slot]) {
        slot++;
    }
    if (slot == NH_WINDOWS) {
        nh_die("more than %d windows of voltages at a time", NH_WINDOWS);
    }
    return slot;
}

/* True when this look settles it: the first right number, or the first wrong one
 * of a window. It is what gets reported then, otherwise all that were seen. */
static bool look_at_lit(nh_check *k, int lit) {
    k->held = lit >= k->low && lit <= k->high;
    bool settled = k->held == (k->kind == NH_LIT);
    k->a = settled ? lit : fmin(k->a, lit);
    k->b = settled ? lit : fmax(k->b, lit);
    return settled;
}

/* Four numbers in one, from left to right; each is below 8192. */
static double packed(int a, int b, int c, int d) {
    return (((double)a * 8192 + b) * 8192 + c) * 8192 + d;
}

/* Likewise of the points that differ from a picture. A display of another size says which, and that no number of points
 * is right. What is wrong goes to the pictures if it settles it, or nobody looks again. */
static bool look_at_picture(nh_device *d, nh_check *k, const nh_frame *f) {
    uint16_t size[2];
    const uint8_t *wanted = nh_tape_at(d, NH_TEXTS)->bytes + k->text;
    memcpy(size, wanted, sizeof size);
    bool fits = f && f->width == size[0] && f->height == size[1], first = k->a > k->b;
    nh_box box = {0, 0, f ? f->width : 0, f ? f->height : 0};
    int differ = fits ? nh_differ(f, wanted + sizeof size, &box) : -1;
    k->held = differ >= 0 && differ >= k->low && differ <= k->high;
    bool settled = k->held == (k->kind == NH_SHOWS);
    /* Of a window that held the most that ever differed. */
    if (settled || first || k->kind == NH_SHOWS || differ > k->a) {
        k->a = differ;
        k->b = differ ? packed(box.left, box.top, box.right, box.bottom) : 0;
    }
    if (f && !k->held && (settled || k->from >= k->to)) {
        nh_keep_picture(d, k->index, f);
    }
    return settled;
}

/* Likewise, but of those before a right colour only the last is worth a word. */
static bool look_at_colors(nh_check *k, nh_colors seen) {
    nh_colors right = {(uint32_t)k->low, (uint32_t)k->high}, both = nh_both(right, seen);
    k->held = both.least == right.least && both.most == right.most;
    bool settled = k->held == (k->kind == NH_COLOR), first = k->a > k->b;
    if (!settled && !first && k->kind == NH_COLOR_THROUGHOUT) {
        seen = nh_both(seen, (nh_colors){(uint32_t)k->a, (uint32_t)k->b});
    }
    k->a = seen.least;
    k->b = seen.most;
    return settled;
}

/* Only the end of its window settles it. What shines when somebody looks first has not lit up. */
static bool look_at_blinking(nh_check *k, bool shines) {
    k->a += k->b > 0 && shines && !k->held;
    k->b = 1;
    k->held = shines;
    return false;
}

static bool look_at_pixels(nh_device *d, nh_check *k) {
    nh_frame f;
    bool any = nh_picture(d, k->index, &f);
    if (k->kind == NH_BLINKS) {
        return look_at_blinking(k, any && nh_lit(&f) > 0);
    }
    if (nh_of_colors(k)) {
        return look_at_colors(k, any ? nh_colors_of(&f) : (nh_colors){0, 0});
    }
    if (nh_of_picture(k)) {
        return look_at_picture(d, k, any ? &f : NULL);
    }
    return look_at_lit(k, any ? nh_lit(&f) : 0);
}

/* The console of a display has a line for each time that somebody looked and another text stood there. */
static void write_down(nh_device *d, int part, const char *text) {
    uint64_t key = 14695981039346656037u;
    for (const char *c = text; *c; c++) {
        key = (key ^ (uint8_t)*c) * 1099511628211u;
    }
    nh_part *p = nh_part_at(d, part);
    if (p->read == key || (!p->read && !*text)) {
        return;
    }
    p->read = key;
    for (const char *c = text; *c; c++) {
        if (*c == '\n') {
            nh_hear(d, part, ' ');
            nh_hear(d, part, '|');
        }
        nh_hear(d, part, *c == '\n' ? ' ' : (uint8_t)*c);
    }
    nh_hear(d, part, '\n');
}

static bool stands_there(const char *text, const uint8_t *wanted, size_t length) {
    for (size_t left = strlen(text); left >= length; left--, text++) {
        if (!memcmp(text, wanted, length)) {
            return true;
        }
    }
    return false;
}

/* The first time that the text stands there settles it, or that it does not where it has to stay. Whoever waits for one
 * looks on behind the end of the window, to say how late it came. */
static void look_for_text(nh_device *d, nh_check *k) {
    nh_frame f;
    const char *text = nh_picture(d, k->index, &f) ? nh_read_picture(&f, font_of(k->index)) : "";
    write_down(d, k->index, text);
    k->held = stands_there(text, nh_tape_at(d, NH_TEXTS)->bytes + k->text, k->length);
    if (k->held == (k->kind != NH_STAYS)) {
        decide(d, k);
        return;
    }
    nh_time last = k->from < k->to ? k->to : k->kind == NH_RECEIVED ? d->end : k->from;
    k->from = k->from < last ? sooner(k->from + LOOK, last) : NH_NEVER;
}

static void open_check(nh_device *d, nh_check *k) {
    if (is_text(k)) {
        look_for_text(d, k);
        return;
    }
    if (nh_of_pixels(k)) {
        if (look_at_pixels(d, k) || k->from >= k->to) {
            decide(d, k);
        } else {
            k->from = sooner(k->from + LOOK, k->to);
        }
        return;
    }
    k->state = NH_WATCHING;
    if (k->kind == NH_VOLTS) {
        k->slot = free_window(d);
        nh_circuit_open(nh_circuit_at(d), d->now, k->slot, k->index);
    } else {
        count_from_here(d, k);
        const nh_telling *t = nh_telling_at(d, k->index);
        if (k->kind == NH_WARMTH && t->told) {
            k->a = k->b = t->now;
        }
    }
}

void nh_check_open(nh_device *d) {
    for (size_t i = 0; i < check_count(d); i++) {
        nh_check *k = check_at(d, i);
        if (k->state == NH_WAITING && !comes_by_itself(k) && k->from == d->now) {
            nh_saw_it(d, NH_OPEN, NH_SAW_OPEN, 0, k->source);
            open_check(d, k);
            nh_check_next(d);
            return;
        }
    }
    nh_saw_it(d, NH_OPEN, NH_SAW_LOOK, 0, 0);
    nh_look(d);
    nh_check_next(d);
}

static void close_check(nh_device *d, nh_check *k) {
    if (k->kind == NH_VOLTS) {
        nh_circuit_close(nh_circuit_at(d), d->now, k->slot, &k->a, &k->b);
    } else {
        add_totals(d, k);
        if (k->kind == NH_WARMTH) {
            settle_warmth(d, k);
        }
    }
    decide(d, k);
}

void nh_check_close(nh_device *d) {
    for (size_t i = 0; i < check_count(d); i++) {
        nh_check *k = check_at(d, i);
        if (k->state == NH_WATCHING && k->to == d->now) {
            nh_saw_it(d, NH_CLOSE, NH_SAW_CLOSE, 0, k->source);
            close_check(d, k);
            break;
        }
    }
    nh_check_next(d);
}

void nh_check_text(nh_device *d, int part) {
    const nh_tape *said = nh_console_at(d, part), *texts = nh_tape_at(d, NH_TEXTS);
    nh_time now = nh_time_of(d);
    for (size_t i = 0; i < check_count(d); i++) {
        nh_check *k = check_at(d, i);
        if (!comes_by_itself(k) || k->index != part || k->state == NH_DECIDED || said->length < k->length ||
            memcmp(said->bytes + said->length - k->length, texts->bytes + k->text, k->length)) {
            continue;
        }
        if (now < k->from) {
            k->a = (double)now;
        } else if (k->kind == NH_RECEIVED || now <= k->to) {
            decide(d, k);
        }
    }
}

/* Totals of open windows go on when the circuit forgets its own. */
static void save_totals(nh_device *d) {
    for (size_t i = 0; i < check_count(d); i++) {
        nh_check *k = check_at(d, i);
        if (k->state == NH_WATCHING && k->kind != NH_VOLTS) {
            add_totals(d, k);
        }
    }
}

static void resume_totals(nh_device *d) {
    for (size_t i = 0; i < check_count(d); i++) {
        nh_check *k = check_at(d, i);
        if (k->state == NH_WATCHING && k->kind != NH_VOLTS) {
            count_from_here(d, k);
        }
    }
}

nh_check nh_check_so_far(nh_device *d, size_t index) {
    nh_check k = *check_at(d, index);
    if (k.state == NH_WATCHING && k.kind == NH_VOLTS) {
        /* Closing a window changes the circuit, so that happens to a copy. */
        size_t size = (nh_circuit_size() + 63) & ~(size_t)63;
        nh_circuit *copy = aligned_alloc(64, size);
        if (!copy) {
            nh_die("out of memory");
        }
        memcpy(copy, nh_circuit_at(d), nh_circuit_size());
        nh_circuit_close(copy, d->now, k.slot, &k.a, &k.b);
        free(copy);
    } else if (k.state == NH_WATCHING) {
        add_totals(d, &k);
        if (k.kind == NH_WARMTH) {
            settle_warmth(d, &k);
        }
    } else if ((k.kind == NH_LIT || k.kind == NH_COLOR) && k.a > k.b) {
        look_at_pixels(d, &k);
    }
    return k;
}

/* ------------------------------------------------------------------- begin */

void nh_forget(nh_device *d) {
    nh_circuit *c = nh_circuit_at(d);
    save_totals(d);
    nh_circuit_reset_stats(c, d->now);
    nh_core_reset_stats(d);
    nh_shaft_reset_stats(d);
    resume_totals(d);
    nh_reset_tellings(d);
    d->counted_from = d->now;
}

static void trace(nh_device *d, bool on) {
    const nh_tape *traced = nh_tape_at(d, NH_TRACED);
    nh_circuit *c = nh_circuit_at(d);
    for (size_t i = 0; i < traced->length; i += sizeof(int32_t)) {
        int32_t net;
        memcpy(&net, traced->bytes + i, sizeof net);
        nh_curve_at(d, net)->length = 0;
        nh_circuit_trace(c, d->now, net, on);
        if (on) {
            nh_trace(c, net, d->now, nh_circuit_volts(c, d->now, net));
        }
    }
}

/* The log and all consoles. */
void nh_forget_words(nh_device *d) {
    nh_tape_at(d, NH_LOG)->length = 0;
    d->lines = d->lines_lost = d->last_line = 0;
    for (int part = 0; part < nh_board.parts; part++) {
        nh_console_at(d, part)->length = nh_lines_at(d, part)->length = 0;
        nh_part_at(d, part)->read = nh_part_at(d, part)->hushed = 0;
    }
}

/* Leaves nothing of an earlier scenario but the state of the device. */
void nh_clear_story(nh_device *d) {
    double min, max;
    for (size_t i = 0; i < check_count(d); i++) {
        const nh_check *k = check_at(d, i);
        if (k->state == NH_WATCHING && k->kind == NH_VOLTS) {
            nh_circuit_close(nh_circuit_at(d), d->now, k->slot, &min, &max);
        }
    }
    trace(d, false);
    static const int cleared[] = {NH_TOLD, NH_PICTURES, NH_STEPS,  NH_TEXTS,    NH_CHECKS, NH_TRACED,
                                  NH_SEEN, NH_ACTS,     NH_MOTION, NH_READINGS, NH_EVENTS};
    for (size_t i = 0; i < sizeof cleared / sizeof *cleared; i++) {
        nh_tape_at(d, cleared[i])->length = 0;
    }
    for (int part = 0; part < nh_board.parts; part++) {
        nh_part_at(d, part)->heard = nh_part_at(d, part)->picture = nh_part_at(d, part)->read = 0;
        nh_part_at(d, part)->missed = false;
    }
    nh_forget_words(d);
    d->gates = (nh_gates){.high = d->gates.high};
    d->steps_done = d->points = d->unread = 0;
    d->curve_step = 1000000; /* 1 us */
    d->origin = d->acted = d->now;
}

/* Steps, expectations and nets to trace are on their tapes. */
void nh_begin(nh_device *d, nh_time length, double ambient, nh_time look_every, bool reads, int beside) {
    nh_forget(d);
    trace(d, true);
    d->end = d->now + length;
    d->look_every = look_every;
    d->reads = reads;
    d->beside = (int8_t)beside;
    d->next_look = look_every ? d->now : NH_NEVER;
    warm(d, ambient, 0);
    nh_check_next(d);
    nh_story_next(d);
    if (nh_moves) {
        nh_moves->begin(d);
    }
}
