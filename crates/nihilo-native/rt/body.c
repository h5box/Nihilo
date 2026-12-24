/* body.c - the bodies of a machine and the motors that move them.
 *
 * Bodies take steps of half a millisecond, circuits thousands of small ones within. For the time of
 * a step the shaft of each motor belongs to the circuit, with an inertia and a torque that stand for all
 * that hangs on it (nh_bodies_lend); shaft.c moves it on in closed form while parts change their torques.
 * At the end the bodies take the step with the mean of what the parts did, and arrive at the same
 * speed. A step ends early when something begins or ends to act from outside.
 *
 * Only in images of machines. */
#include "body.h"

#include "core.h"
#include "nh_acts.h"

#include <string.h>

#define STEP (500 * NH_US)
/* What acts from outside does so to the microsecond: steps are not shorter. */
#define SHORTEST NH_US

/* Bytes of recorded motion. When there are more, every second moment goes, again and again. */
#define MOTION_KEPT ((size_t)32 << 20)

typedef struct body {
    nh_time since;            /* the step under way began */
    nh_time every, next_look; /* moments that are recorded lie so far apart at least */
} body;

static const size_t LENT = (sizeof(body) + 7) / 8 * 8;

static size_t bodies_at(void) {
    return LENT + (size_t)nh_moving.links * sizeof(nh_lent);
}
static size_t size(void) {
    return bodies_at() + nh_bodies_size(&nh_moving);
}

static body *body_of(nh_device *d) {
    return (body *)((uint8_t *)d + nh_at.bodies);
}
static nh_lent *lent_of(nh_device *d) {
    return (nh_lent *)((uint8_t *)body_of(d) + LENT);
}
static nh_bodies *bodies_of(nh_device *d) {
    return (nh_bodies *)((uint8_t *)body_of(d) + bodies_at());
}

static void look_less(nh_device *d, nh_tape *t, size_t moment) {
    size_t left = 0;
    for (size_t i = 0; i < t->length; i += 2 * moment, left += moment) {
        memmove(t->bytes + left, t->bytes + i, moment);
    }
    t->length = left;
    body *b = body_of(d);
    b->every = b->every ? 2 * b->every : 2 * STEP;
}

/* Where all joints are now. */
static void record(nh_device *d) {
    nh_tape *t = nh_tape_at(d, NH_MOTION);
    const nh_bodies *b = bodies_of(d);
    if (d->now < body_of(d)->next_look) {
        return;
    }
    size_t moment = sizeof d->now + 3 * sizeof(double) * (size_t)nh_moving.links;
    if (t->length + moment > MOTION_KEPT / nh_tight) {
        look_less(d, t, moment);
    }
    body_of(d)->next_look = d->now + body_of(d)->every;
    nh_add(t, &d->now, sizeof d->now);
    for (int i = 0; i < nh_moving.links; i++) {
        const nh_link_state *s = &b->link[i];
        double seen[3] = {s->angle, s->speed, s->passed};
        nh_add(t, seen, sizeof seen);
    }
}

/* Up to now. */
static void end_step(nh_device *d) {
    nh_bodies *b = bodies_of(d);
    if (d->now == body_of(d)->since) {
        return;
    }
    double seconds = (double)(d->now - body_of(d)->since) / NH_S;
    for (int i = 0; i < nh_drive_count; i++) {
        int link = nh_drives[i].link;
        nh_bodies_take(b, seconds, link, &lent_of(d)[link], nh_shaft_look(d, nh_drives[i].net).speed);
    }
    nh_bodies_step(&nh_moving, b, seconds);
    body_of(d)->since = d->now;
}

static nh_time sooner_than(nh_time t, nh_time now, nh_time next) {
    return t > now && t < next ? t : next;
}

static void begin_step(nh_device *d) {
    nh_bodies *b = bodies_of(d);
    const nh_tape *t = nh_tape_at(d, NH_ACTS);
    int count = (int)(t->length / sizeof(nh_act));
    const nh_act *acts = (const nh_act *)(const void *)t->bytes;
    nh_acts_tell(acts, count, d->now, b);
    nh_time next = d->now + STEP;
    for (int i = 0; i < count; i++) {
        next = sooner_than(acts[i].from, d->now, sooner_than(acts[i].until, d->now, next));
    }
    next = next < d->now + SHORTEST ? d->now + SHORTEST : next;
    for (int i = 0; i < nh_drive_count; i++) {
        /* What the parts on the shaft say about themselves counts, while they do. */
        double rotor = nh_shaft_look(d, nh_drives[i].net).rotor;
        nh_bodies_rotor(b, nh_drives[i].link, rotor > 0 ? rotor : nh_moving.link[nh_drives[i].link].rotor);
    }
    nh_bodies_lend(&nh_moving, b, (double)(next - d->now) / NH_S, lent_of(d));
    for (int i = 0; i < nh_drive_count; i++) {
        const nh_lent *l = &lent_of(d)[nh_drives[i].link];
        nh_shaft_lend(d, nh_drives[i].net, l->angle, l->speed, l->inertia, l->torque);
    }
    d->due[NH_BODIES] = next;
    nh_others_next(d);
}

static void due(nh_device *d) {
    end_step(d);
    record(d);
    begin_step(d);
}

static void start(nh_device *d) {
    const char *wrong = nh_bodies_check(&nh_moving);
    if (wrong) {
        nh_die("the bodies: %s", wrong);
    }
    nh_bodies_start(&nh_moving, bodies_of(d));
    body_of(d)->since = d->now;
    begin_step(d);
}

static void begin(nh_device *d) {
    end_step(d);
    body_of(d)->every = body_of(d)->next_look = 0;
    record(d);
    begin_step(d);
}

static bool place(nh_device *d, int link, double angle) {
    if (link < 0 || link >= nh_moving.links ||
        (nh_moving.link[link].joint != NH_HINGE && nh_moving.link[link].joint != NH_SLIDE)) {
        return false;
    }
    end_step(d);
    nh_bodies_place(&nh_moving, bodies_of(d), link, angle, 0);
    return true;
}

static bool has(int link) {
    return link >= 0 && link < nh_moving.links;
}

static uint32_t unsolved(nh_device *d) {
    return bodies_of(d)->unsolved;
}

const nh_mover nh_body = {size, start, begin, due, place, has, unsolved};
