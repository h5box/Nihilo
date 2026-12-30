/* nh_watch.c - see nh_watch.h. */
#include "nh_watch.h"

#include <math.h>
#include <string.h>

size_t nh_watch_size(const nh_watch *w) {
    return offsetof(nh_watch_state, bodies) + nh_bodies_size(w->machine);
}

const char *nh_watch_check(const nh_watch *w) {
    const char *wrong = nh_bodies_check(w->machine);
    if (wrong)
        return wrong;
    if (!(w->step > 0))
        return "a step has no length";
    if (w->joints > NH_WATCHED || w->boards > NH_WATCHED)
        return "too many joints or boards";
    for (int i = 0; i < w->boards; i++)
        if (w->board[i].before >= i || !(w->board[i].ohms >= 0))
            return "a board stands before the one that feeds it";
    for (int i = 0; i < w->joints; i++) {
        const nh_watch_joint *j = &w->joint[i];
        if (j->link < 0 || j->link >= w->machine->links || w->machine->link[j->link].ratio == 0)
            return "a joint has no motor";
        if (j->board >= w->boards || j->every < 1 || !(j->volts > 0) || j->late < 0 ||
            (!j->drive && j->late >= j->every))
            return "a joint has no supply or no orders";
        if (!(j->limits.velocity > 0) || !(j->limits.acceleration > 0) || !(j->limits.jerk > 0))
            return "a joint has no limits";
    }
    return NULL;
}

double nh_watch_time(const nh_watch *w, const nh_watch_state *s) {
    return (double)s->steps * w->step;
}

/* It rests at its target. */
static void rest(const nh_watch_joint *j, nh_watch_joint_state *m, double at, double now) {
    m->target = (float)at;
    m->begun = now;
    m->place = at;
    m->speed = m->ahead = 0;
    motion_plan(&m->way, (motion_state){.position = m->target}, m->target, &j->limits);
}

/* What was taken in the last step makes the volts of this one. */
static void feed(const nh_watch *w, nh_watch_state *s) {
    double amps[NH_WATCHED] = {0};
    for (int i = 0; i < w->joints; i++)
        if (w->joint[i].board >= 0)
            amps[w->joint[i].board] += s->joint[i].amps;
    for (int i = w->boards - 1; i >= 0; i--)
        if (w->board[i].before >= 0)
            amps[w->board[i].before] += amps[i];
    s->amps = 0;
    for (int i = 0; i < w->boards; i++) {
        const nh_watch_board *b = &w->board[i];
        if (b->before < 0)
            s->amps += amps[i];
        s->board[i] = b->before < 0 ? b->volts : fmax(s->board[b->before] - b->ohms * amps[i], 0);
    }
}

void nh_watch_start(const nh_watch *w, nh_watch_state *s) {
    memset(s, 0, offsetof(nh_watch_state, bodies));
    nh_bodies_start(w->machine, &s->bodies);
    for (int i = 0; i < w->joints; i++) {
        nh_bodies_place(w->machine, &s->bodies, w->joint[i].link, w->joint[i].start, 0);
        rest(&w->joint[i], &s->joint[i], w->joint[i].start, 0);
        s->joint[i].drive.awake = w->joint[i].as_drive.wakes;
        s->joint[i].comes = -1;
    }
    feed(w, s);
}

void nh_watch_go(const nh_watch *w, nh_watch_state *s, const double *goals) {
    double time = nh_watch_time(w, s);
    motion_state now[NH_WATCHED];
    motion_limits limits[NH_WATCHED];
    motion_way way[NH_WATCHED];
    float to[NH_WATCHED];
    for (int i = 0; i < w->joints; i++) {
        nh_watch_joint_state *m = &s->joint[i];
        if (m->led)
            rest(&w->joint[i], m, m->place, time);
        m->led = false;
        now[i] = motion_at(&m->way, (float)(time - m->begun));
        to[i] = m->target = isnan(goals[i]) ? m->target : (float)goals[i];
        limits[i] = w->joint[i].limits;
    }
    motion_together(way, now, to, limits, w->joints);
    for (int i = 0; i < w->joints; i++) {
        s->joint[i].way = way[i];
        s->joint[i].begun = time;
    }
}

void nh_watch_lead(const nh_watch *w, nh_watch_state *s, int joint, double place, double speed) {
    (void)w;
    nh_watch_joint_state *m = &s->joint[joint];
    m->led = true;
    m->place = place;
    m->speed = speed;
}

void nh_watch_stop(const nh_watch *w, nh_watch_state *s, bool pressed) {
    for (int i = 0; i < w->joints && s->stopped && !pressed; i++) {
        nh_watch_joint_state *m = &s->joint[i];
        if (!w->joint[i].stops)
            continue;
        m->drive = (nh_watched_state){.body = m->drive.body, .copper = m->drive.copper};
        /* It is told its registers anew before its first goal. */
        m->servo = (nh_servo_state){.copper = m->servo.copper, .body = m->servo.body};
        m->comes = -1;
        rest(&w->joint[i], m, s->bodies.link[w->joint[i].link].angle, nh_watch_time(w, s));
        m->led = false;
    }
    s->stopped = pressed;
}

void nh_watch_push(nh_watch_state *s, int link, const double force[3], const double point[3]) {
    static const double none[3] = {0, 0, 0};
    nh_bodies_push(&s->bodies, link, force, point, none);
}

static void cross(const double a[3], const double b[3], double out[3]) {
    out[0] = a[1] * b[2] - a[2] * b[1];
    out[1] = a[2] * b[0] - a[0] * b[2];
    out[2] = a[0] * b[1] - a[1] * b[0];
}

/* v + 2 w (q x v) + 2 q x (q x v) */
static void turned(const double q[4], const double v[3], double out[3]) {
    double c[3], d[3];
    cross(&q[1], v, c);
    cross(&q[1], c, d);
    for (int i = 0; i < 3; i++)
        out[i] = v[i] + 2 * q[0] * c[i] + 2 * d[i];
}

/* What hangs on each link, itself with it: kg, and kg m of its centre in the world. */
typedef struct {
    double kg, at[3];
} hanging;

static void hang(const nh_machine *m, const double (*at)[3], const double (*turn)[4], hanging *all) {
    for (int k = 0; k < m->links; k++) {
        double c[3];
        turned(turn[k], m->link[k].centre, c);
        all[k].kg = m->link[k].mass;
        for (int i = 0; i < 3; i++)
            all[k].at[i] = m->link[k].mass * (at[k][i] + c[i]);
    }
    for (int k = m->links - 1; k > 0; k--) {
        int p = m->link[k].parent;
        if (p < 0)
            continue;
        all[p].kg += all[k].kg;
        for (int i = 0; i < 3; i++)
            all[p].at[i] += all[k].at[i];
    }
}

/* The torque with which a joint holds that up while nothing moves. */
static double bears(const nh_machine *m, int link, const double at[3], const double turn[4], const hanging *h) {
    double axis[3], arm[3], moment[3], out = 0;
    turned(turn, m->link[link].axis, axis);
    if (m->link[link].joint == NH_SLIDE) {
        for (int i = 0; i < 3; i++)
            out -= h->kg * m->gravity[i] * axis[i];
        return out;
    }
    for (int i = 0; i < 3; i++)
        arm[i] = h->at[i] - h->kg * at[i];
    cross(arm, m->gravity, moment);
    for (int i = 0; i < 3; i++)
        out -= moment[i] * axis[i];
    return out;
}

/* `share`: times what it may be. */
static void look(nh_watch_beyond *b, double share, double time) {
    if (share <= 1)
        return;
    if (b->worst == 0)
        b->first = time;
    if (share > b->worst) {
        b->worst = share;
        b->most = time;
    }
}

static void judge(const nh_watch *w, const nh_watch_joint *j, nh_watch_joint_state *m, const nh_link_state *l,
                  double time) {
    if (j->torque > 0)
        look(&m->beyond[NH_BEYOND_TORQUE], fabs(l->passed) / j->torque, time);
    if (j->speed > 0)
        look(&m->beyond[NH_BEYOND_SPEED], fabs(l->speed) / j->speed, time);
    if (j->high > 0)
        look(&m->beyond[NH_BEYOND_VOLTS], fmax(j->low / fmax(m->volts, 1e-9), m->volts / j->high), time);
    const bool gives =
        j->drive ? m->drive.awake < j->as_drive.wakes || nh_watched_believable(&j->as_drive, &m->drive, w->around)
                 : (!m->servo.ordered && !m->servo.lost) || nh_servo_believable(&j->as_servo, &m->servo, w->around);
    if (!gives && m->beyond[NH_BEYOND_TRUST].worst == 0)
        m->beyond[NH_BEYOND_TRUST] = (nh_watch_beyond){1, time, time};
}

/* Torque of a drive for the coming step. `came`: an order has. */
static double drive(const nh_watch *w, const nh_watch_joint *j, nh_watch_joint_state *m, double angle, double speed,
                    bool came) {
    const nh_order o = {m->place, m->speed, m->ahead, j->most, j->kp, j->kd};
    const double torque =
        nh_watched_step(&j->as_drive, &m->drive, came ? &o : NULL, angle, speed, m->volts, w->around, w->step);
    m->amps = m->drive.amps;
    m->warm = m->drive.body + m->drive.copper;
    return torque;
}

/* The same of a servo, which borrows its shaft, the one in front of any further gear. */
static void servo(const nh_watch *w, const nh_watch_joint *j, nh_watch_joint_state *m, nh_bodies *b,
                  const nh_lent *shaft, bool stopped) {
    const double ratio = w->machine->link[j->link].ratio, there = m->sent * ratio;
    const double *goal = !stopped && m->comes == 0 ? &there : NULL;
    const double speed =
        nh_servo_step(&j->as_servo, &m->servo, goal, shaft, stopped ? 0 : m->volts, w->around, w->step);
    if (m->comes >= 0)
        m->comes--;
    nh_bodies_take(b, w->step, j->link, shaft, speed);
    m->torque = m->servo.torque * ratio;
    m->amps = stopped ? 0 : m->servo.amps;
    m->warm = m->servo.copper;
}

void nh_watch_step(const nh_watch *w, nh_watch_state *s) {
    double at[NH_LINKS][3], turn[NH_LINKS][4], time = nh_watch_time(w, s);
    hanging hangs[NH_LINKS];
    nh_lent lent[NH_LINKS];
    bool known = false, servos = false;
    feed(w, s);
    for (int i = 0; i < w->joints; i++) {
        const nh_watch_joint *j = &w->joint[i];
        nh_watch_joint_state *m = &s->joint[i];
        const nh_link_state *l = &s->bodies.link[j->link];
        const double angle = l->rotor_angle, speed = l->rotor_speed; /* of the shaft, where the encoder sits */
        m->volts = j->board >= 0 ? s->board[j->board] : j->volts;
        const bool comes = s->steps % (uint64_t)j->every == 0;
        if (comes) {
            m->ahead = 0;
            if (!m->led) {
                motion_state p = motion_at(&m->way, (float)(time - m->begun));
                m->place = p.position;
                m->speed = p.velocity;
                m->ahead = j->inertia * p.acceleration;
            }
            if (j->weight && !known) {
                nh_bodies_poses(w->machine, &s->bodies, at, turn);
                hang(w->machine, at, turn, hangs);
                known = true;
            }
            if (j->weight)
                m->ahead += bears(w->machine, j->link, at[j->link], turn[j->link], &hangs[j->link]);
        }
        if (!j->drive) {
            if (comes) {
                m->sent = m->place;
                m->comes = j->late;
            }
            servos = true;
            continue;
        }
        if (s->stopped && j->stops) {
            /* A brake that is open takes as long as after the loss of the supply. */
            const bool holds = m->drive.awake < j->as_drive.parts || m->drive.powerless >= j->as_drive.drops;
            m->torque = holds ? -j->as_drive.shorted * speed : 0;
            m->drive.powerless += w->step;
            m->amps = 0;
        } else {
            m->torque = drive(w, j, m, angle, speed, comes);
        }
        judge(w, j, m, l, time);
        nh_bodies_motor(&s->bodies, j->link, m->torque / w->machine->link[j->link].ratio);
    }
    if (servos)
        nh_bodies_lend(w->machine, &s->bodies, w->step, lent);
    for (int i = 0; servos && i < w->joints; i++) {
        const nh_watch_joint *j = &w->joint[i];
        if (j->drive)
            continue;
        servo(w, j, &s->joint[i], &s->bodies, &lent[j->link], s->stopped && j->stops);
        judge(w, j, &s->joint[i], &s->bodies.link[j->link], time);
    }
    nh_bodies_step(w->machine, &s->bodies, w->step);
    s->steps++;
}

int nh_watch_row(const nh_watch *w) {
    return NH_WATCH_HEAD + NH_WATCH_LINK * w->machine->links + NH_WATCH_JOINT * w->joints;
}

void nh_watch_tell(const nh_watch *w, const nh_watch_state *s, float *row) {
    double at[NH_LINKS][3], turn[NH_LINKS][4], since = INFINITY;
    int who = -1, what = 0;
    for (int i = 0; i < w->joints; i++)
        for (int k = 0; k < NH_BEYONDS; k++) {
            const nh_watch_beyond *b = &s->joint[i].beyond[k];
            if (b->worst > 0 && b->first < since)
                who = i, what = k, since = b->first;
        }
    const double head[NH_WATCH_HEAD] = {
        nh_watch_time(w, s), w->boards ? s->board[0] : 0, s->amps, s->stopped, who, what, who < 0 ? 0 : since};
    for (int i = 0; i < NH_WATCH_HEAD; i++)
        *row++ = (float)head[i];
    nh_bodies_poses(w->machine, &s->bodies, at, turn);
    for (int k = 0; k < w->machine->links; k++) {
        for (int i = 0; i < 3; i++)
            *row++ = (float)at[k][i];
        for (int i = 0; i < 4; i++)
            *row++ = (float)turn[k][i];
    }
    for (int i = 0; i < w->joints; i++) {
        const nh_watch_joint *j = &w->joint[i];
        const nh_watch_joint_state *m = &s->joint[i];
        const nh_link_state *l = &s->bodies.link[j->link];
        const double out[NH_WATCH_JOINT] = {
            l->angle, l->speed, m->torque, j->torque > 0 ? fabs(m->torque) / j->torque : 0, m->warm, m->volts};
        for (int k = 0; k < NH_WATCH_JOINT; k++)
            *row++ = (float)out[k];
    }
}
