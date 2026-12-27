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
        if (j->board >= w->boards || j->every < 1 || !(j->volts > 0))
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
        double warm = m->inside.warm;
        memset(&m->inside, 0, sizeof m->inside);
        m->inside.warm = warm;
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

static void judge(const nh_watch_joint *j, nh_watch_joint_state *m, double speed, double time) {
    if (j->torque > 0)
        look(&m->beyond[NH_BEYOND_TORQUE], fabs(m->torque) / j->torque, time);
    if (j->speed > 0)
        look(&m->beyond[NH_BEYOND_SPEED], fabs(speed) / j->speed, time);
    if (j->high > 0)
        look(&m->beyond[NH_BEYOND_VOLTS], fmax(j->low / fmax(m->volts, 1e-9), m->volts / j->high), time);
}

void nh_watch_step(const nh_watch *w, nh_watch_state *s) {
    double at[NH_LINKS][3], turn[NH_LINKS][4], time = nh_watch_time(w, s);
    hanging hangs[NH_LINKS];
    bool known = false;
    feed(w, s);
    for (int i = 0; i < w->joints; i++) {
        const nh_watch_joint *j = &w->joint[i];
        nh_watch_joint_state *m = &s->joint[i];
        const nh_link_state *l = &s->bodies.link[j->link];
        const double angle = l->angle, speed = l->speed;
        m->volts = j->board >= 0 ? s->board[j->board] : j->volts;
        if (s->steps % (uint64_t)j->every == 0) {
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
        if (s->stopped && j->stops) {
            m->torque = -j->brake * speed;
            m->amps = 0;
        } else {
            /* A loop that sets a duty hears of a place alone. To the others speed and torque ahead come as places. */
            const nh_reduced *r = &j->numbers;
            double asked = m->place;
            if (!r->open && r->kp > 0)
                asked += (r->kd * m->speed + m->ahead) / r->kp;
            m->torque = nh_reduced_step(r, &m->inside, asked, angle, speed, m->volts / j->volts, w->step);
            double watts = m->torque * speed + j->copper * m->torque * m->torque + j->idle;
            m->amps = m->volts > 0 ? watts / m->volts : 0;
        }
        judge(j, m, speed, time);
        nh_bodies_motor(&s->bodies, j->link, m->torque / w->machine->link[j->link].ratio);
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
            l->angle, l->speed, m->torque, j->torque > 0 ? fabs(m->torque) / j->torque : 0, m->inside.warm, m->volts};
        for (int k = 0; k < NH_WATCH_JOINT; k++)
            *row++ = (float)out[k];
    }
}
