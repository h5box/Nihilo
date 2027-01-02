/* body.c - the bodies of a machine and the motors that move them.
 *
 * Bodies take steps of half a millisecond, circuits thousands of small ones within. For the time of
 * a step the shaft of each motor belongs to the circuit, with an inertia and a torque that stand for all
 * that hangs on it (nh_bodies_lend); shaft.c moves it on in closed form while parts change their torques.
 * At the end the bodies take the step with the mean of what the parts did, and arrive at the same
 * speed. A step ends early when something begins or ends to act from outside, and steps are shorter while a joint
 * presses on something.
 *
 * Only in images of machines. */
#include "body.h"

#include "core.h"
#include "nh_acts.h"

#include <math.h>
#include <string.h>

#define STEP (500 * NH_US)
/* What acts from outside does so to the microsecond: steps are not shorter. */
#define SHORTEST NH_US
/* kg m2: between two steps a shaft that goes along keeps its speed. */
#define HEAVY 1e9

/* Bytes of recorded motion, without what touches. When there are more, every second moment goes, again and again. */
#define MOTION_KEPT ((size_t)32 << 20)

typedef struct body {
    nh_time since;            /* the step under way began */
    nh_time every, next_look; /* moments that are recorded lie so far apart at least */
    uint64_t moments, last;   /* how many are recorded, and where the last one begins */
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

/* A moment is its time; of every link the angle, speed and torque of its joint, and the force on what lies in its way;
 * what pulls at each rod; where each free link is; and where there are pads, how many of them press on something, each
 * with its pad, its block and N. */
static size_t one_moment(void) {
    size_t free = 0;
    for (int i = 0; i < nh_moving.links; i++) {
        free += nh_moving.link[i].joint == NH_FREE;
    }
    size_t numbers = 4 * (size_t)nh_moving.links + (size_t)nh_moving.rods + 7 * free;
    return sizeof(nh_time) + numbers * sizeof(double);
}

typedef struct press {
    uint16_t pad, block;
    float newtons;
} press;

static bool touches(void) {
    return nh_moving.pads > 0 && nh_moving.blocks > 0;
}

/* Of the moment that begins there, with what touches. */
static size_t moment_at(const nh_tape *t, size_t at) {
    size_t own = one_moment();
    uint32_t count = 0;
    if (!touches()) {
        return own;
    }
    memcpy(&count, t->bytes + at + own, sizeof count);
    return own + sizeof count + count * sizeof(press);
}

static void look_less(nh_device *d, nh_tape *t) {
    body *b = body_of(d);
    size_t left = 0, next;
    uint64_t kept = 0, seen = 0;
    for (size_t i = 0; i < t->length; i = next) {
        size_t long_ = moment_at(t, i);
        next = i + long_;
        if (seen++ % 2 == 0) {
            memmove(t->bytes + left, t->bytes + i, long_);
            b->last = left;
            left += long_;
            kept++;
        }
    }
    t->length = left;
    b->moments = kept;
    b->every = b->every ? 2 * b->every : 2 * STEP;
}

/* Where all joints are now. */
static void record(nh_device *d) {
    nh_tape *t = nh_tape_at(d, NH_MOTION);
    const nh_bodies *b = bodies_of(d);
    if (d->now < body_of(d)->next_look) {
        return;
    }
    if ((body_of(d)->moments + 1) * one_moment() > MOTION_KEPT / nh_tight) {
        look_less(d, t);
    }
    body_of(d)->last = t->length;
    body_of(d)->moments++;
    body_of(d)->next_look = d->now + body_of(d)->every;
    nh_add(t, &d->now, sizeof d->now);
    for (int i = 0; i < nh_moving.links; i++) {
        const nh_link_state *s = &b->link[i];
        double seen[4] = {s->angle, s->speed, s->passed, s->pinched};
        nh_add(t, seen, sizeof seen);
    }
    for (int i = 0; i < nh_moving.rods; i++) {
        double pulls = nh_bodies_rod(&nh_moving, b, i);
        nh_add(t, &pulls, sizeof pulls);
    }
    for (int i = 0; i < nh_moving.links; i++) {
        if (nh_moving.link[i].joint == NH_FREE) {
            nh_add(t, b->link[i].at, sizeof b->link[i].at);
            nh_add(t, b->link[i].turn, sizeof b->link[i].turn);
        }
    }
    if (touches()) {
        press all[NH_TOUCHING];
        uint32_t count = 0;
        for (int p = 0; p < nh_moving.pads; p++) {
            for (int q = 0; q < nh_moving.blocks; q++) {
                double newtons = nh_bodies_press(&nh_moving, b, p, q);
                if (newtons > 0 && count < NH_TOUCHING) {
                    all[count++] = (press){(uint16_t)p, (uint16_t)q, (float)newtons};
                }
            }
        }
        nh_add(t, &count, sizeof count);
        nh_add(t, all, count * sizeof all[0]);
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
    nh_time next = d->now + (nh_time)(nh_bodies_fine(&nh_moving, b, (double)STEP / NH_S) * NH_S);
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
        nh_shaft_lend(d, nh_drives[i].net, l);
    }
    for (int i = 0; i < nh_turned_count; i++) {
        const nh_turned_info *t = &nh_turned[i];
        const nh_link_state *s = &b->link[t->link];
        /* What sits on it cannot slow it down. */
        nh_shaft_lend(
            d, t->net,
            &(nh_lent){.angle = s->angle * t->ratio + t->zero, .speed = s->speed * t->ratio, .inertia = HEAVY});
    }
    d->due[NH_BODIES] = next;
    nh_others_next(d);
}

static void due(nh_device *d) {
    /* A rotor that has just told its weight asks for a new step, not for another look at the same moment. */
    bool later = d->now != body_of(d)->since;
    end_step(d);
    if (later) {
        record(d);
    }
    begin_step(d);
}

static void start(nh_device *d) {
    const char *wrong = nh_bodies_check(&nh_moving);
    if (wrong) {
        nh_die("the bodies: %s", wrong);
    }
    nh_bodies_start(&nh_moving, bodies_of(d));
    body_of(d)->since = d->now;
    record(d);
    begin_step(d);
}

static void begin(nh_device *d) {
    static const double nothing[3];
    static const nh_thing none;
    end_step(d);
    /* What the scenario before did ends with it. */
    for (int i = 0; i < nh_moving.links; i++) {
        nh_bodies_block(bodies_of(d), i, 0);
        nh_bodies_twist(bodies_of(d), i, 0);
        nh_bodies_push(bodies_of(d), i, nothing, nothing, nothing);
        nh_bodies_pinch(bodies_of(d), i, &none);
    }
    nh_tape_at(d, NH_MOTION)->length = 0;
    body_of(d)->every = body_of(d)->next_look = body_of(d)->moments = body_of(d)->last = 0;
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
    body_of(d)->next_look = d->now;
    record(d);
    begin_step(d);
    return true;
}

static bool put(nh_device *d, int link, const double pose[7]) {
    double length = 0;
    for (int i = 0; i < 7; i++) {
        if (!(fabs(pose[i]) < 1e6)) {
            return false;
        }
        length += i < 3 ? 0 : pose[i] * pose[i];
    }
    if (link < 0 || link >= nh_moving.links || nh_moving.link[link].joint != NH_FREE || fabs(length - 1) > 1e-9) {
        return false;
    }
    end_step(d);
    nh_bodies_put(&nh_moving, bodies_of(d), link, pose, pose + 3);
    body_of(d)->next_look = d->now;
    record(d);
    begin_step(d);
    return true;
}

static bool has(int link) {
    return link >= 0 && link < nh_moving.links;
}

/* Of a joint that is held and let go only the later counts, so there are four for each link at most. */
static nh_deed about(nh_deed deed) {
    return deed == NH_LET_GO ? NH_HOLD : deed;
}

static void act(nh_device *d, const nh_act *a) {
    nh_tape *t = nh_tape_at(d, NH_ACTS);
    end_step(d);
    size_t left = 0, before = 0;
    for (size_t i = 0; i < t->length; i += sizeof *a) {
        nh_act old;
        memcpy(&old, t->bytes + i, sizeof old);
        bool begun = old.from <= d->now;
        if (begun && old.link == a->link && about(old.deed) == about(a->deed)) {
            continue;
        }
        memcpy(t->bytes + left, &old, sizeof old);
        left += sizeof old;
        before = begun ? left : before;
    }
    t->length = left;
    nh_add(t, a, sizeof *a);
    memmove(t->bytes + before + sizeof *a, t->bytes + before, left - before);
    memcpy(t->bytes + before, a, sizeof *a);
    begin_step(d);
}

static void forget(nh_device *d) {
    nh_tape *t = nh_tape_at(d, NH_MOTION);
    body *b = body_of(d);
    if (b->moments > 1) {
        size_t moment = t->length - b->last;
        memmove(t->bytes, t->bytes + b->last, moment);
        t->length = moment;
        b->last = 0, b->moments = 1;
    }
    b->every = 0;
}

static uint32_t unsolved(nh_device *d) {
    return bodies_of(d)->unsolved;
}

const nh_mover nh_body = {size, start, begin, due, place, put, has, act, forget, unsolved};
