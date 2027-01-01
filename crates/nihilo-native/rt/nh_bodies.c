/* nh_bodies.c - see nh_bodies.h.
 *
 * All vectors that take part in the dynamics stand along the axes of the world and refer
 * to one point per tree, the origin of its first link at the moment, taken as at rest: angular
 * part first, then the linear one. Inertias of links behind each other then just add up.
 *
 * With M the matrix of masses, c all that needs no acceleration, h the step, and v the
 * speeds at its end, a step solves
 *
 *     (M + h B + h2 K) v = M v0 + h (t - c - K (q0 - rest)) + h f(v)
 *
 * where f is what falls with the speed in pieces of straight lines: dry friction,
 * stops, gears with play. This is the minimum of a convex function, which Newton's
 * method with an exact search along its direction reaches in a few rounds, usually one. A row
 * of the matrix is empty but for the joints between it and the world, so factors
 * have no more entries than the matrix itself (Featherstone, "Rigid Body Dynamics
 * Algorithms", 2008, chapters 6 and 8). The rotor behind an elastic gear is
 * one more joint at the end of such a chain.
 */
#include "nh_bodies.h"
#include "nh_math.h"

#include <math.h>
#include <string.h>

#define NH_DOFS (NH_LINKS * 2 + 6)
#define NH_ROWS (NH_LINKS * 6 + NH_TOUCHING * 2 + NH_TIES)
#define NH_FEW 64 /* rounds of Newton's method before it is called a failure */

/* ------------------------------------------------------------------ vectors */

static double dot(const double a[3], const double b[3]) {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

/* out must be neither a nor b */
static void cross(double out[3], const double a[3], const double b[3]) {
    out[0] = a[1] * b[2] - a[2] * b[1];
    out[1] = a[2] * b[0] - a[0] * b[2];
    out[2] = a[0] * b[1] - a[1] * b[0];
}

static double positive(double x) {
    return x > 0 ? x : 0;
}

static void turned(double out[3], const double r[3][3], const double a[3]) {
    for (int i = 0; i < 3; i++)
        out[i] = dot(r[i], a);
}

static void quat_times(double out[4], const double a[4], const double b[4]) {
    double w = a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3];
    double x = a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2];
    double y = a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1];
    double z = a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0];
    double unit = 1 / sqrt(w * w + x * x + y * y + z * z);
    out[0] = w * unit, out[1] = x * unit, out[2] = y * unit, out[3] = z * unit;
}

/* Turns by `angle` about a unit vector. */
static void quat_about(double out[4], const double axis[3], double angle) {
    double half = angle * 0.07957747154594767; /* in turns */
    double s = nh_sin_turns(half);
    out[0] = nh_sin_turns(half + 0.25);
    for (int i = 0; i < 3; i++)
        out[i + 1] = s * axis[i];
}

static void matrix_of(double r[3][3], const double q[4]) {
    double w = q[0], x = q[1], y = q[2], z = q[3];
    r[0][0] = 1 - 2 * (y * y + z * z), r[0][1] = 2 * (x * y - w * z), r[0][2] = 2 * (x * z + w * y);
    r[1][0] = 2 * (x * y + w * z), r[1][1] = 1 - 2 * (x * x + z * z), r[1][2] = 2 * (y * z - w * x);
    r[2][0] = 2 * (x * z - w * y), r[2][1] = 2 * (y * z + w * x), r[2][2] = 1 - 2 * (x * x + y * y);
}

/* Inertia of something rigid about the point of reference. */
typedef struct {
    double mass, moment[3]; /* mass times centre */
    double i[6];            /* xx yy zz xy xz yz */
} rigid;

static void momentum(double out[6], const rigid *b, const double v[6]) {
    const double *w = v, *u = v + 3, *h = b->moment, *i = b->i;
    double a[3], c[3];
    cross(a, h, u);
    cross(c, w, h);
    out[0] = i[0] * w[0] + i[3] * w[1] + i[4] * w[2] + a[0];
    out[1] = i[3] * w[0] + i[1] * w[1] + i[5] * w[2] + a[1];
    out[2] = i[4] * w[0] + i[5] * w[1] + i[2] * w[2] + a[2];
    for (int k = 0; k < 3; k++)
        out[k + 3] = b->mass * u[k] + c[k];
}

static double dot6(const double a[6], const double b[6]) {
    return dot(a, b) + dot(a + 3, b + 3);
}

/* Adds a mass at d with inertia i about itself. */
static void add_mass(rigid *b, double mass, const double d[3]) {
    double x = d[0], y = d[1], z = d[2];
    b->mass += mass;
    for (int k = 0; k < 3; k++)
        b->moment[k] += mass * d[k];
    b->i[0] += mass * (y * y + z * z), b->i[1] += mass * (x * x + z * z), b->i[2] += mass * (x * x + y * y);
    b->i[3] -= mass * x * y, b->i[4] -= mass * x * z, b->i[5] -= mass * y * z;
}

/* ------------------------------------------------------------------ belts */

/* What the joints that a belt runs over add to the angle or the speed that its rotor sees. */
static bool belted(const nh_link *l) {
    for (int i = 0; i < NH_OVER; i++)
        if (l->by[i] != 0)
            return true;
    return false;
}
static double over_angle(const nh_link *l, const nh_bodies *b) {
    double sum = 0;
    for (int i = 0; i < NH_OVER; i++)
        sum += l->by[i] != 0 ? l->by[i] * b->link[l->over[i]].angle : 0;
    return sum;
}
static double over_speed(const nh_link *l, const nh_bodies *b) {
    double sum = 0;
    for (int i = 0; i < NH_OVER; i++)
        sum += l->by[i] != 0 ? l->by[i] * b->link[l->over[i]].speed : 0;
    return sum;
}

/* ------------------------------------------------------------------ the tree */

/* Everything about one moment. Lives on the stack. */
typedef struct {
    int dofs;
    int first[NH_LINKS]; /* degree of freedom of a link, -1: none; its rotor's is the next */
    int tip[NH_LINKS];   /* last one between the world and a link, or -1 */
    int before[NH_DOFS]; /* the next one towards the world, or -1 */
    double at[NH_LINKS][3], turn[NH_LINKS][4], r[NH_LINKS][3][3];
    double origin[NH_LINKS][3]; /* point of reference */
    double axis[NH_DOFS][6];
    rigid body[NH_LINKS];
    double speed[NH_LINKS][6];
    double v[NH_DOFS];
    double bias[NH_DOFS];       /* torque that it takes to accelerate nothing */
    double m[NH_DOFS][NH_DOFS]; /* only the row of a joint towards the world is filled */
    double h[NH_DOFS][NH_DOFS]; /* the same with what a step adds, and its factors */
} moment;

static bool moves(const nh_link *l) {
    return l->joint == NH_HINGE || l->joint == NH_SLIDE;
}

static bool elastic(const nh_link *l) {
    return moves(l) && l->ratio != 0 && l->stiffness > 0;
}

/* Of the rotor as seen at the joint. */
static double rotor_of(const nh_link *l, const nh_link_state *s) {
    return moves(l) ? s->rotor * l->ratio * l->ratio : 0;
}

static void poses(const nh_machine *m, const nh_bodies *b, moment *n) {
    for (int k = 0; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        const nh_link_state *s = &b->link[k];
        if (l->joint == NH_FREE) {
            memcpy(n->at[k], s->at, sizeof s->at);
            memcpy(n->turn[k], s->turn, sizeof s->turn);
        } else {
            double turn[4], step[3], q[4];
            memcpy(step, l->at, sizeof step);
            memcpy(turn, l->turn, sizeof turn);
            if (l->joint == NH_HINGE) {
                quat_about(q, l->axis, s->angle - l->zero);
                quat_times(turn, turn, q);
            } else if (l->joint == NH_SLIDE) {
                double r[3][3], way[3];
                matrix_of(r, turn);
                turned(way, r, l->axis);
                for (int i = 0; i < 3; i++)
                    step[i] += way[i] * (s->angle - l->zero);
            }
            if (l->parent < 0) {
                memcpy(n->at[k], step, sizeof step);
                memcpy(n->turn[k], turn, sizeof turn);
            } else {
                turned(n->at[k], n->r[l->parent], step);
                for (int i = 0; i < 3; i++)
                    n->at[k][i] += n->at[l->parent][i];
                quat_times(n->turn[k], n->turn[l->parent], turn);
            }
        }
        matrix_of(n->r[k], n->turn[k]);
    }
}

static void body_of(const nh_link *l, const nh_link_state *s, const moment *n, int k, rigid *out) {
    /* R I R', with I symmetric */
    const double *a = l->inertia;
    const double i[3][3] = {{a[0], a[3], a[4]}, {a[3], a[1], a[5]}, {a[4], a[5], a[2]}};
    double ri[3][3], d[3];
    for (int x = 0; x < 3; x++)
        for (int y = 0; y < 3; y++)
            ri[x][y] = dot(n->r[k][x], i[y]);
    memset(out, 0, sizeof *out);
    out->i[0] = dot(ri[0], n->r[k][0]), out->i[1] = dot(ri[1], n->r[k][1]), out->i[2] = dot(ri[2], n->r[k][2]);
    out->i[3] = dot(ri[0], n->r[k][1]), out->i[4] = dot(ri[0], n->r[k][2]), out->i[5] = dot(ri[1], n->r[k][2]);
    turned(d, n->r[k], l->centre);
    for (int x = 0; x < 3; x++)
        d[x] += n->at[k][x] - n->origin[k][x];
    add_mass(out, l->mass, d);
    if (s->load > 0) {
        turned(d, n->r[k], s->load_at);
        for (int x = 0; x < 3; x++)
            d[x] += n->at[k][x] - n->origin[k][x];
        add_mass(out, s->load, d);
    }
}

/* Poses, speeds, masses, and the torques that hold everything on its course. */
static void look(const nh_machine *m, const nh_bodies *b, moment *n) {
    static const double nothing[6];
    double course[NH_LINKS][6], force[NH_LINKS][6];
    rigid whole[NH_LINKS];
    poses(m, b, n);
    n->dofs = 0;
    for (int k = 0; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        const nh_link_state *s = &b->link[k];
        int p = l->parent, d = n->dofs;
        const double *before = p < 0 ? nothing : n->speed[p];
        memcpy(n->origin[k], p < 0 ? n->at[k] : n->origin[p], sizeof n->origin[k]);
        memcpy(n->speed[k], before, sizeof n->speed[k]);
        if (p < 0) {
            course[k][0] = course[k][1] = course[k][2] = 0;
            for (int i = 0; i < 3; i++)
                course[k][i + 3] = -m->gravity[i];
        } else {
            memcpy(course[k], course[p], sizeof course[k]);
        }
        n->first[k] = -1;
        n->tip[k] = p < 0 ? -1 : n->tip[p];
        double arm[3];
        for (int i = 0; i < 3; i++)
            arm[i] = n->at[k][i] - n->origin[k][i];
        int count = l->joint == NH_FREE ? 6 : moves(l) ? 1 : 0;
        for (int i = 0; i < count; i++) {
            double *a = n->axis[d + i];
            memset(a, 0, sizeof n->axis[0]);
            if (l->joint == NH_HINGE) {
                turned(a, n->r[k], l->axis);
                cross(a + 3, arm, a);
                n->v[d] = s->speed;
            } else if (l->joint == NH_SLIDE) {
                turned(a + 3, n->r[k], l->axis);
                n->v[d] = s->speed;
            } else if (i < 3) {
                a[i + 3] = 1;
                n->v[d + i] = s->velocity[i];
            } else {
                for (int x = 0; x < 3; x++)
                    a[x] = n->r[k][x][i - 3];
                cross(a + 3, arm, a);
                n->v[d + i] = s->spin[i - 3];
            }
            n->before[d + i] = i ? d + i - 1 : n->tip[k];
            for (int x = 0; x < 6; x++)
                n->speed[k][x] += a[x] * n->v[d + i];
        }
        /* An axis is carried along by the link that turns about it; the three ways of a free
         * link are not. */
        for (int i = l->joint == NH_FREE ? 3 : 0; i < count; i++) {
            const double *a = n->axis[d + i], *w = n->speed[k];
            double x[3], y[3], z[3];
            cross(x, w, a);
            cross(y, w, a + 3);
            cross(z, w + 3, a);
            for (int j = 0; j < 3; j++) {
                course[k][j] += x[j] * n->v[d + i];
                course[k][j + 3] += (y[j] + z[j]) * n->v[d + i];
            }
        }
        if (count) {
            n->first[k] = d;
            n->tip[k] = d + count - 1;
            n->dofs += count;
        }
        if (elastic(l)) {
            memset(n->axis[d + 1], 0, sizeof n->axis[0]);
            n->before[d + 1] = d;
            n->v[d + 1] = s->rotor_speed;
            n->dofs++;
        }

        body_of(l, s, n, k, &n->body[k]);
        whole[k] = n->body[k];
        double held[6], moving[6], x[3], y[3], z[3], where[3];
        momentum(held, &n->body[k], course[k]);
        momentum(moving, &n->body[k], n->speed[k]);
        cross(x, n->speed[k], moving);
        cross(y, n->speed[k] + 3, moving + 3);
        cross(z, n->speed[k], moving + 3);
        turned(where, n->r[k], s->point);
        for (int i = 0; i < 3; i++)
            where[i] += arm[i];
        double pushed[3];
        cross(pushed, where, s->force);
        for (int i = 0; i < 3; i++) {
            force[k][i] = held[i] + x[i] + y[i] - pushed[i] - s->moment[i];
            force[k][i + 3] = held[i + 3] + z[i] - s->force[i];
        }
        if (s->twist != 0 && moves(l)) {
            /* An axis stands about the common origin: of a slide it is a way, so a force through the joint. */
            const double *way = n->axis[d] + (l->joint == NH_SLIDE ? 3 : 0);
            double about[3];
            cross(about, arm, way);
            for (int i = 0; i < 3; i++) {
                force[k][i] -= s->twist * (l->joint == NH_SLIDE ? about[i] : way[i]);
                force[k][i + 3] -= l->joint == NH_SLIDE ? s->twist * way[i] : 0;
            }
        }
    }

    for (int k = m->links - 1; k >= 0; k--) {
        const nh_link *l = &m->link[k];
        int d = n->first[k], p = l->parent;
        int count = d < 0 ? 0 : l->joint == NH_FREE ? 6 : 1;
        for (int i = count - 1; i >= 0; i--) {
            double pulled[6];
            momentum(pulled, &whole[k], n->axis[d + i]);
            for (int j = d + i; j >= 0; j = n->before[j])
                n->m[d + i][j] = dot6(pulled, n->axis[j]);
            n->bias[d + i] = dot6(force[k], n->axis[d + i]);
        }
        if (elastic(l)) {
            for (int j = d + 1; j >= 0; j = n->before[j])
                n->m[d + 1][j] = 0;
            n->m[d + 1][d + 1] = rotor_of(l, &b->link[k]);
            n->bias[d + 1] = 0;
        } else if (count == 1) {
            n->m[d][d] += rotor_of(l, &b->link[k]);
        }
        if (p >= 0) {
            whole[p].mass += whole[k].mass;
            for (int i = 0; i < 3; i++)
                whole[p].moment[i] += whole[k].moment[i];
            for (int i = 0; i < 6; i++) {
                whole[p].i[i] += whole[k].i[i];
                force[p][i] += force[k][i];
            }
        }
    }
}

/* ------------------------------------------------------------------ equations */

static void factor(moment *n) {
    for (int k = n->dofs - 1; k >= 0; k--)
        for (int i = n->before[k]; i >= 0; i = n->before[i]) {
            double a = n->h[k][i] / n->h[k][k];
            for (int j = i; j >= 0; j = n->before[j])
                n->h[i][j] -= a * n->h[k][j];
            n->h[k][i] = a;
        }
}

static void solve(const moment *n, double x[NH_DOFS]) {
    for (int i = n->dofs - 1; i >= 0; i--)
        for (int j = n->before[i]; j >= 0; j = n->before[j])
            x[j] -= n->h[i][j] * x[i];
    for (int i = 0; i < n->dofs; i++) {
        x[i] /= n->h[i][i];
        for (int j = n->before[i]; j >= 0; j = n->before[j])
            x[i] -= n->h[i][j] * x[j];
    }
}

/* y = (M + diag) x */
static void times(const moment *n, const double diag[NH_DOFS], const double x[NH_DOFS], double y[NH_DOFS]) {
    for (int i = 0; i < n->dofs; i++) {
        y[i] = (n->m[i][i] + diag[i]) * x[i];
        for (int j = n->before[i]; j >= 0; j = n->before[j]) {
            y[i] += n->m[i][j] * x[j];
            y[j] += n->m[i][j] * x[i];
        }
    }
}

/* Something that pushes against a speed: force(v) never rises. In straight pieces, but for a pad
 * that slides, whose force of constant size turns with its way. */
typedef struct {
    enum { NH_RUB, NH_WALL, NH_SLIP } kind;
    int dof, less;   /* acts on v[dof] - v[less]; less -1: on v[dof] alone */
    double up, down; /* rubs: greatest force against a positive and a negative speed; slips: `up` in all directions */
    double start;    /* wall: force at speed 0 */
    double slope;    /* and how it falls with the speed */
    int side;        /* pushes only upwards, only downwards, 0: both ways */
    /* Of a contact: how fast each joint moves the pad along an axis, for a slip along two; then dof is not used. */
    const double (*way)[NH_DOFS];
} row;

static double along(const double *way, const double *v, int dofs) {
    double sum = 0;
    for (int i = 0; i < dofs; i++)
        sum += way[i] * v[i];
    return sum;
}

static double relative(const row *r, const double *v, int dofs) {
    if (r->way)
        return along(r->way[0], v, dofs);
    return v[r->dof] - (r->less < 0 ? 0 : v[r->less]);
}

/* Which of its pieces speed v is on. */
static int piece(const row *r, double v) {
    if (r->kind == NH_RUB)
        return v > NH_CREEP ? 1 : v < -NH_CREEP ? -1 : v > 0 ? 2 : 0;
    double f = r->start - r->slope * v;
    return r->side == 0 || (r->side > 0 ? f > 0 : f < 0);
}

/* What it does at speed v, and the slope there. */
static double answer(const row *r, double v, double *slope) {
    double most = v > 0 ? r->up : r->down;
    if (r->kind == NH_RUB) {
        if (v > NH_CREEP || v < -NH_CREEP) {
            *slope = 0;
            return v > 0 ? -most : most;
        }
        *slope = most / NH_CREEP;
        return -*slope * v;
    }
    double f = r->start - r->slope * v;
    if ((r->side > 0 && f <= 0) || (r->side < 0 && f >= 0)) {
        *slope = 0;
        return 0;
    }
    *slope = r->slope;
    return f;
}

/* Force of a slip at the speeds v, and how it falls: slope[0] and slope[1] along the axes, slope[2]
 * across. */
static void slip(const row *r, const double v[2], double force[2], double slope[3]) {
    double fast = nh_hypot(v[0], v[1]), size = r->up / (fast > NH_CREEP ? fast : NH_CREEP);
    force[0] = -size * v[0], force[1] = -size * v[1];
    slope[0] = slope[1] = size, slope[2] = 0;
    if (fast > NH_CREEP) {
        double x = v[0] / fast, y = v[1] / fast;
        slope[0] = size * y * y, slope[1] = size * x * x, slope[2] = -size * x * y;
    }
}

static double pushes(const row *r, const double *v, int dofs) {
    double unused;
    return answer(r, relative(r, v, dofs), &unused);
}

/* Finds v with (M + diag) v = right + h * the answers of all rows, starting from the v given. */
static bool settle(moment *n, const double diag[NH_DOFS], const double right[NH_DOFS], const row *rows, int count,
                   double h, double v[NH_DOFS]) {
    int on[NH_ROWS];
    double from[NH_ROWS][2], way[NH_ROWS][2];
    bool still = false;
    for (int round = 0; round <= NH_FEW; round++) {
        double g[NH_DOFS], step[NH_DOFS], bent[NH_DOFS];
        times(n, diag, v, g);
        for (int i = 0; i < n->dofs; i++) {
            step[i] = right[i] - g[i];
            for (int j = i; j >= 0; j = n->before[j])
                n->h[i][j] = n->m[i][j];
            n->h[i][i] += diag[i];
        }
        bool same = round > 0;
        for (int i = 0; i < count; i++) {
            const row *r = &rows[i];
            if (r->kind == NH_SLIP) {
                double at[2] = {along(r->way[0], v, n->dofs), along(r->way[1], v, n->dofs)}, f[2], s[3];
                slip(r, at, f, s);
                for (int j = 0; j < n->dofs; j++) {
                    double x = r->way[0][j], y = r->way[1][j];
                    step[j] += h * (f[0] * x + f[1] * y);
                    double hx = h * (s[0] * x + s[2] * y), hy = h * (s[2] * x + s[1] * y);
                    for (int k = j; k >= 0; k = n->before[k])
                        n->h[j][k] += hx * r->way[0][k] + hy * r->way[1][k];
                }
                /* While it slides the equations are bent: solved once the speed stays. */
                double fast = nh_hypot(at[0], at[1]);
                int now = fast > NH_CREEP;
                same = same && now == on[i] &&
                       (!now || nh_hypot(at[0] - from[i][0], at[1] - from[i][1]) <= 1e-9 * fast + 1e-12);
                on[i] = now;
                continue;
            }
            double slope, at = relative(r, v, n->dofs), f = h * answer(r, at, &slope), s = h * slope;
            int now = piece(r, at);
            same = same && now == on[i];
            on[i] = now;
            if (r->way) {
                for (int j = 0; j < n->dofs; j++) {
                    step[j] += f * r->way[0][j];
                    for (int k = j; k >= 0; k = n->before[k])
                        n->h[j][k] += s * r->way[0][j] * r->way[0][k];
                }
                continue;
            }
            step[r->dof] += f;
            n->h[r->dof][r->dof] += s;
            if (r->less >= 0) {
                step[r->less] -= f;
                n->h[r->less][r->less] += s;
                n->h[r->dof][r->less] -= s;
            }
        }
        /* The last round went the whole way within one piece of every row: solved. A row that ends exactly where two of
         * its pieces meet is thrown from one to the other by the rounding alone, for ever: solved as well, for nothing
         * moves any more. Whoever asks what the bodies weigh wants the matrix as it is here. */
        if (same || (still && round == NH_FEW))
            return true;
        factor(n);
        solve(n, step);

        /* Along v + a step the residue falls steadily; it shall be 0. */
        times(n, diag, step, bent);
        double flat = 0, steep = 0;
        for (int i = 0; i < n->dofs; i++) {
            flat += step[i] * (right[i] - g[i]);
            steep += step[i] * bent[i];
        }
        double low = 0, high = 1, a = 1;
        for (int j = 0; j < count; j++) {
            bool two = rows[j].kind == NH_SLIP;
            from[j][0] = relative(&rows[j], v, n->dofs);
            way[j][0] = relative(&rows[j], step, n->dofs);
            from[j][1] = two ? along(rows[j].way[1], v, n->dofs) : 0;
            way[j][1] = two ? along(rows[j].way[1], step, n->dofs) : 0;
        }
        for (int i = 0; i < 60; i++) {
            double rest = flat - a * steep, falls = steep, slope;
            for (int j = 0; j < count; j++) {
                double x = way[j][0], y = way[j][1];
                if (rows[j].kind == NH_SLIP) {
                    double at[2] = {from[j][0] + a * x, from[j][1] + a * y}, f[2], s[3];
                    slip(&rows[j], at, f, s);
                    rest += h * (x * f[0] + y * f[1]);
                    falls += h * (s[0] * x * x + s[1] * y * y + 2 * s[2] * x * y);
                    continue;
                }
                rest += h * x * answer(&rows[j], from[j][0] + a * x, &slope);
                falls += h * x * x * slope;
            }
            if (rest >= 0) {
                low = a;
                if (a == 1)
                    break;
            } else {
                high = a;
            }
            double next = falls > 0 ? a + rest / falls : a;
            if (fabs(next - a) <= 1e-12)
                break;
            a = next > low && next < high ? next : 0.5 * (low + high);
        }
        double fast = 0, moved = 0;
        for (int i = 0; i < n->dofs; i++) {
            v[i] += a * step[i];
            fast = fmax(fast, fabs(v[i]));
            moved = fmax(moved, fabs(step[i]));
        }
        still = moved <= 1e-13 * fast + 1e-16;
    }
    return false;
}

/* Of what rubs at one place the part of one cause, which takes at most `part` of `up` or `down`. */
static double share(double part, double rubbed, double up, double down) {
    double all = rubbed > 0 ? down : up;
    return all > 0 ? part / all * rubbed : 0;
}

/* Dry friction of a gear grows with what it passes on. `given` comes from the motor, `passed` is
 * what the joint gets; both are those of the last step. */
static void losses(const nh_link *l, const nh_link_state *s, double *up, double *down) {
    double drives = (1 - l->efficiency) * fabs(s->given), driven = (1 - l->efficiency_back) * fabs(s->passed);
    *up += s->passed > 0 ? drives : driven;
    *down += s->passed > 0 ? driven : drives;
}

/* N m, more than any gear holds. */
#define LOCKED 1e6

/* A gear that takes more than all of what the load gives it lets no load move it: from rest only its motor does. What
 * it holds is then whatever is needed, and hangs on no step before. A rotor that still turns may carry it on, so it is
 * only so at rest. */
static void locks(const nh_link *l, const nh_link_state *s, double *up, double *down) {
    if (l->efficiency_back > 0 || fabs(s->speed) > NH_CREEP)
        return;
    double drives = s->motor * l->ratio;
    if (drives <= 0)
        *up += LOCKED;
    if (drives >= 0)
        *down += LOCKED;
}

/* ------------------------------------------------------------------ what touches */

/* Behind the links in the state for every pad and block: the force along the world, and how much of it is across. */
#define NH_FORCES 4

static const double *force_of(const nh_machine *m, const nh_bodies *b, int pad, int block) {
    return (const double *)&b->link[m->links] + NH_FORCES * (pad * m->blocks + block);
}

typedef struct {
    int pad, block;
    int first;              /* row across; the one along follows */
    double axis[3][3];      /* across, out of the block; two along its face */
    double way[3][NH_DOFS]; /* speed of the pad against the block along these, for each joint */
} contact;

/* How deep a point stands in a cylinder about z, less than 0 outside, and the way out. */
static double depth_round(const double half[3], const double in[3], double way[3]) {
    double from_axis = nh_hypot(in[0], in[1]), side = from_axis - half[0], end = fabs(in[2]) - half[2];
    double x = from_axis > 0 ? in[0] / from_axis : 1, y = from_axis > 0 ? in[1] / from_axis : 0;
    double up = in[2] < 0 ? -1 : 1;
    if (side > 0 || end > 0) {
        double out = positive(side), over = positive(end), far = sqrt(out * out + over * over);
        way[0] = x * out / far, way[1] = y * out / far, way[2] = up * over / far;
        return -far;
    }
    bool through_end = end > side;
    way[0] = through_end ? 0 : x, way[1] = through_end ? 0 : y, way[2] = through_end ? up : 0;
    return through_end ? -end : -side;
}

/* How deep a pad stands in a block, and the way out. */
static double depth(const nh_machine *m, const moment *n, int pad, int block, double out[3], double where[3]) {
    const nh_pad *p = &m->pad[pad];
    const nh_block *q = &m->block[block];
    double centre[3], at[3], turn[4], r[3][3], in[3], deep;
    memcpy(centre, p->at, sizeof centre);
    if (p->link >= 0)
        turned(centre, n->r[p->link], p->at);
    memcpy(at, q->at, sizeof at);
    memcpy(turn, q->turn, sizeof turn);
    if (q->link >= 0) {
        turned(at, n->r[q->link], q->at);
        quat_times(turn, n->turn[q->link], q->turn);
    }
    matrix_of(r, turn);
    for (int i = 0; i < 3; i++) {
        centre[i] += p->link >= 0 ? n->at[p->link][i] : 0;
        at[i] = centre[i] - at[i] - (q->link >= 0 ? n->at[q->link][i] : 0);
    }
    for (int i = 0; i < 3; i++)
        in[i] = r[0][i] * at[0] + r[1][i] * at[1] + r[2][i] * at[2];
    double way[3] = {0, 0, 1};
    if (q->half[0] == 0 && q->half[1] == 0 && q->half[2] == 0) {
        deep = p->radius - in[2];
    } else if (q->round) {
        deep = p->radius + depth_round(q->half, in, way);
    } else {
        double off[3], far, near = INFINITY;
        int side = 0;
        for (int i = 0; i < 3; i++) {
            double left = q->half[i] - fabs(in[i]);
            off[i] = left >= 0 ? 0 : in[i] < 0 ? left : -left;
            if (left < near)
                near = left, side = i;
        }
        far = sqrt(dot(off, off));
        if (far > 0) {
            for (int i = 0; i < 3; i++)
                way[i] = off[i] / far;
            deep = p->radius - far;
        } else {
            /* The centre is inside: out through the nearest side. */
            way[0] = way[1] = way[2] = 0;
            way[side] = in[side] < 0 ? -1 : 1;
            deep = p->radius + near;
        }
    }
    turned(out, r, way);
    for (int i = 0; i < 3; i++)
        where[i] = centre[i] - p->radius * out[i];
    return deep;
}

/* Adds the speed of a point of a link. */
static void point_speed(const moment *n, int link, const double where[3], double sign, double out[3]) {
    if (link < 0)
        return;
    double arm[3], w[3];
    for (int i = 0; i < 3; i++)
        arm[i] = where[i] - n->origin[link][i];
    cross(w, n->speed[link], arm);
    for (int i = 0; i < 3; i++)
        out[i] += sign * (w[i] + n->speed[link][i + 3]);
}

/* Adds what each joint that carries a link does to the speed of a point of it. */
static void carried(const moment *n, int link, double sign, const double where[3], contact *c) {
    if (link < 0)
        return;
    double arm[3], w[3];
    for (int i = 0; i < 3; i++)
        arm[i] = where[i] - n->origin[link][i];
    for (int d = n->tip[link]; d >= 0; d = n->before[d]) {
        cross(w, n->axis[d], arm);
        for (int i = 0; i < 3; i++)
            w[i] += n->axis[d][i + 3];
        for (int i = 0; i < 3; i++)
            c->way[i][d] += sign * dot(c->axis[i], w);
    }
}

/* Behind the forces of the pads. */
static size_t rods_at(const nh_machine *m) {
    return sizeof(nh_bodies) + (size_t)m->links * sizeof(nh_link_state) +
           sizeof(double[NH_FORCES]) * (size_t)m->pads * (size_t)m->blocks;
}

/* How much longer a rod is than it wants to be, m, and how fast each joint draws it out. */
static double drawn(const nh_machine *m, const moment *n, int rod, double way[NH_DOFS]) {
    const nh_rod *r = &m->rod[rod];
    double end[2][3], out[3];
    for (int e = 0; e < 2; e++) {
        int k = r->link[e];
        if (k >= 0)
            turned(end[e], n->r[k], r->at[e]);
        for (int i = 0; i < 3; i++)
            end[e][i] = k >= 0 ? end[e][i] + n->at[k][i] : r->at[e][i];
    }
    for (int i = 0; i < 3; i++)
        out[i] = end[1][i] - end[0][i];
    double length = sqrt(dot(out, out));
    memset(way, 0, sizeof(double[NH_DOFS]));
    for (int i = 0; i < 3; i++)
        out[i] = length > 0 ? out[i] / length : 0;
    for (int e = 0; e < 2; e++) {
        int k = r->link[e];
        if (k < 0)
            continue;
        double arm[3], w[3];
        for (int i = 0; i < 3; i++)
            arm[i] = end[e][i] - n->origin[k][i];
        for (int d = n->tip[k]; d >= 0; d = n->before[d]) {
            cross(w, n->axis[d], arm);
            for (int i = 0; i < 3; i++)
                w[i] += n->axis[d][i + 3];
            way[d] += (e ? 1 : -1) * dot(out, w);
        }
    }
    return length - r->length;
}

/* Finds everything that touches, or will within the step; the rows say how it pushes. False if there is no room. */
static bool touch(const nh_machine *m, const nh_bodies *b, const moment *n, double h, contact *all, int *touching,
                  row *rows, int *count) {
    *touching = 0;
    for (int p = 0; p < m->pads; p++)
        for (int q = 0; q < m->blocks; q++) {
            const nh_pad *pad = &m->pad[p];
            if (pad->link == m->block[q].link)
                continue;
            double out[3], where[3], deep = depth(m, n, p, q, out, where);
            double v[3] = {0};
            point_speed(n, pad->link, where, 1, v);
            point_speed(n, m->block[q].link, where, -1, v);
            if (deep < 0 && deep - h * dot(v, out) < 0)
                continue;
            if (*touching == NH_TOUCHING)
                return false;
            contact *c = &all[*touching];
            memset(c, 0, sizeof *c);
            c->pad = p, c->block = q, c->first = *count;
            memcpy(c->axis[0], out, sizeof out);
            double other[3] = {fabs(out[0]) < 0.7, fabs(out[0]) >= 0.7, 0};
            cross(c->axis[1], out, other);
            double long_ = sqrt(dot(c->axis[1], c->axis[1]));
            for (int i = 0; i < 3; i++)
                c->axis[1][i] /= long_;
            cross(c->axis[2], out, c->axis[1]);
            carried(n, pad->link, 1, where, c);
            carried(n, m->block[q].link, -1, where, c);
            bool fixed = true;
            for (int d = 0; d < n->dofs; d++)
                fixed = fixed && c->way[0][d] == 0 && c->way[1][d] == 0 && c->way[2][d] == 0;
            if (fixed)
                continue;
            double slope = h * pad->stiffness + (deep > 0 ? pad->damping : 0);
            rows[(*count)++] = (row){NH_WALL, 0, -1, 0, 0, pad->stiffness * deep, slope, 1, &c->way[0]};
            double holds = m->friction ? m->friction[p * m->blocks + q] : pad->friction;
            double most = positive(holds * dot(force_of(m, b, p, q), out));
            rows[(*count)++] = (row){.kind = NH_SLIP, .up = most, .way = &c->way[1]};
            (*touching)++;
        }
    return true;
}

/* A pad on one link that touches another ties joints together that are not on one chain: from
 * here on the matrix is a full one. */
static void fill(moment *n) {
    for (int i = 0; i < n->dofs; i++) {
        bool on[NH_DOFS] = {false};
        for (int j = i; j >= 0; j = n->before[j])
            on[j] = true;
        for (int j = 0; j < i; j++)
            if (!on[j])
                n->m[i][j] = 0;
    }
    for (int i = 0; i < n->dofs; i++)
        n->before[i] = i - 1;
}

/* rad of the swing of what presses on a spring, for each step: its force is then within 2 %. */
#define NH_SWING 0.3

/* rad/s with which a link swings on what lies in its way, with all that moves along. */
static double swing(const moment *n, const nh_link_state *s, int link) {
    moment alone = *n;
    for (int i = 0; i < n->dofs; i++)
        for (int j = i; j >= 0; j = n->before[j])
            alone.h[i][j] = n->m[i][j];
    factor(&alone);
    double x[NH_DOFS] = {0};
    x[n->first[link]] = 1;
    solve(&alone, x);
    return sqrt(s->thing.stiffness * s->thing.lever * s->thing.lever * x[n->first[link]]);
}

/* The coming step: the moment it starts from, the speeds it leads to, what pushes meanwhile. */
typedef struct {
    moment n;
    double v[NH_DOFS];
    row rows[NH_ROWS];
    int rub[NH_LINKS], wall[NH_LINKS], gear[NH_LINKS], thing[NH_LINKS]; /* rows of a link, -1: none */
    int turn[NH_LINKS];                                                 /* what rubs at its rotor */
    double up[NH_LINKS], down[NH_LINKS];                                /* most that rubs at a joint */
    double turn_up[NH_LINKS], turn_down[NH_LINKS];                      /* and at its rotor */
    contact contacts[NH_TOUCHING];
    int touching;
    double way[NH_TIES][NH_DOFS]; /* of belts and rods */
    int ties, rods;               /* how many, and the first row of a rod */
} coming;

/* False if the equations were not solved to the end. The stops of the link `without`, and what lies in its way, are
 * taken away; -1: of none. */
static bool foresee(const nh_machine *m, const nh_bodies *b, double h, int without, coming *c) {
    moment *n = &c->n;
    double right[NH_DOFS], diag[NH_DOFS] = {0}, none[NH_DOFS] = {0};
    row *rows = c->rows;
    int count = 0, *rub = c->rub, *wall = c->wall, *gear = c->gear, *turn = c->turn, *thing = c->thing;
    c->ties = 0;
    look(m, b, n);
    memcpy(c->v, n->v, sizeof(double) * (size_t)n->dofs);
    times(n, none, n->v, right);
    for (int i = 0; i < n->dofs; i++)
        right[i] -= h * n->bias[i];

    for (int k = 0; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        const nh_link_state *s = &b->link[k];
        int d = n->first[k];
        rub[k] = wall[k] = gear[k] = turn[k] = thing[k] = -1;
        if (!moves(l))
            continue;
        int driven = elastic(l) ? d + 1 : d;
        right[driven] += h * s->motor * l->ratio;
        right[d] -= h * l->spring * (s->angle - l->rest);
        diag[d] += h * (l->damping + h * l->spring);

        double up = l->friction + s->block, down = up;
        if (elastic(l)) {
            double rotor_up = l->rotor_friction, rotor_down = rotor_up;
            losses(l, s, &rotor_up, &rotor_down);
            c->turn_up[k] = rotor_up, c->turn_down[k] = rotor_down;
            diag[d + 1] += h * l->rotor_damping;
            if (rotor_up > 0 || rotor_down > 0) {
                turn[k] = count;
                rows[count++] = (row){.kind = NH_RUB, .dof = d + 1, .less = -1, .up = rotor_up, .down = rotor_down};
            }
            /* The rotor ahead by more than half the play pushes the joint up, so the rotor down. */
            double ahead = s->rotor_angle - s->angle - over_angle(l, b), half = 0.5 * l->backlash;
            double give = h * l->stiffness, slow = give + l->gear_damping;
            gear[k] = count;
            const double(*way)[NH_DOFS] = NULL;
            if (belted(l)) {
                double *each = c->way[c->ties];
                way = (const double(*)[NH_DOFS]) & c->way[c->ties++];
                memset(each, 0, sizeof(double[NH_DOFS]));
                each[d + 1] = 1, each[d] = -1;
                for (int i = 0; i < NH_OVER; i++)
                    if (l->by[i] != 0)
                        each[n->first[l->over[i]]] -= l->by[i];
            }
            if (half > 0) {
                /* Before the teeth touch there is nothing to damp. */
                rows[count++] =
                    (row){NH_WALL, d + 1, d, 0, 0, -l->stiffness * (ahead - half), ahead > half ? slow : give, -1, way};
                rows[count++] =
                    (row){NH_WALL, d + 1, d, 0, 0, -l->stiffness * (ahead + half), ahead < -half ? slow : give, 1, way};
            } else {
                rows[count++] = (row){NH_WALL, d + 1, d, 0, 0, -l->stiffness * ahead, slow, 0, way};
            }
        } else if (l->ratio != 0) {
            up += l->rotor_friction, down += l->rotor_friction;
            losses(l, s, &up, &down);
            locks(l, s, &up, &down);
            diag[d] += h * l->rotor_damping;
            c->turn_up[k] = up, c->turn_down[k] = down;
        }
        c->up[k] = up, c->down[k] = down;
        if (up > 0 || down > 0) {
            rub[k] = count;
            if (!elastic(l))
                turn[k] = count;
            rows[count++] = (row){.kind = NH_RUB, .dof = d, .less = -1, .up = up, .down = down};
        }
        if (l->lower < l->upper && k != without) {
            /* Only the stop that is nearer can be reached in one step. */
            int side = s->angle < 0.5 * (l->lower + l->upper) ? 1 : -1;
            double from = side > 0 ? l->lower - s->angle : l->upper - s->angle;
            /* Damped from a moment before it touches: undamped, the first step would store what
             * throws it back. */
            double slope = h * l->stop_stiffness + l->stop_damping;
            wall[k] = count;
            rows[count++] = (row){NH_WALL, d, -1, 0, 0, l->stop_stiffness * from, slope, side, NULL};
        }
        if (s->thing.side && k != without) {
            double stiff = s->thing.stiffness * s->thing.lever * s->thing.lever;
            double from = s->thing.angle - s->angle;
            thing[k] = count;
            /* By where the joint is when the step begins: then nothing is lost, and the blow is as hard as it is. That
             * holds for steps that are short against the swing, as nh_bodies_fine makes them; in longer ones it would
             * blow up. */
            double late =
                from * s->thing.side > -2 * h * fabs(s->speed) && swing(n, s, k) * h > NH_SWING ? h * stiff : 0;
            rows[count++] = (row){NH_WALL, d, -1, 0, 0, stiff * from, late, s->thing.side, NULL};
        }
    }

    bool room = touch(m, b, n, h, c->contacts, &c->touching, rows, &count);
    for (int i = 0; i < c->touching; i++)
        if (m->block[c->contacts[i].block].link >= 0 && m->pad[c->contacts[i].pad].link >= 0) {
            fill(n);
            break;
        }
    c->rods = count;
    for (int i = 0; i < m->rods; i++) {
        const nh_rod *r = &m->rod[i];
        double *way = c->way[c->ties++], longer = drawn(m, n, i, way);
        /* Where it is at the end of the step, as far as its ends go straight on. */
        rows[count++] = (row){NH_WALL,
                              0,
                              -1,
                              0,
                              0,
                              -r->stiffness * longer,
                              h * r->stiffness + r->damping,
                              0,
                              (const double(*)[NH_DOFS])way};
    }
    if (m->rods > 0)
        fill(n);
    return settle(n, diag, right, rows, count, h, c->v) && room;
}

void nh_bodies_step(const nh_machine *m, nh_bodies *b, double h) {
    coming c;
    if (!foresee(m, b, h, -1, &c))
        b->unsolved++;
    const double *v = c.v;
    const row *rows = c.rows;

    double *forces = (double *)&b->link[m->links];
    memset(forces, 0, sizeof(double[NH_FORCES]) * (size_t)m->pads * (size_t)m->blocks);
    for (int i = 0; i < c.touching; i++) {
        const contact *t = &c.contacts[i];
        double *force = forces + NH_FORCES * (t->pad * m->blocks + t->block);
        double sliding[2] = {along(t->way[1], v, c.n.dofs), along(t->way[2], v, c.n.dofs)}, held[2], unused[3];
        slip(&rows[t->first + 1], sliding, held, unused);
        double across = pushes(&rows[t->first], v, c.n.dofs);
        for (int x = 0; x < 3; x++)
            force[x] = across * t->axis[0][x] + held[0] * t->axis[1][x] + held[1] * t->axis[2][x];
        force[3] = across;
    }

    double *pulls = (double *)((char *)b + rods_at(m));
    for (int i = 0; i < m->rods; i++)
        pulls[i] = -pushes(&rows[c.rods + i], v, c.n.dofs);

    for (int k = 0; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        nh_link_state *s = &b->link[k];
        int d = c.n.first[k];
        if (l->joint == NH_FREE) {
            double way[3], turn[4];
            for (int i = 0; i < 3; i++) {
                s->velocity[i] = v[d + i];
                s->spin[i] = v[d + 3 + i];
                s->at[i] += h * s->velocity[i];
            }
            double fast = sqrt(dot(s->spin, s->spin));
            for (int i = 0; i < 3; i++)
                way[i] = fast > 0 ? s->spin[i] / fast : 0;
            quat_about(turn, way, fast * h);
            quat_times(s->turn, s->turn, turn);
        }
        if (!moves(l))
            continue;
        s->rubbed = c.rub[k] < 0 ? 0 : pushes(&rows[c.rub[k]], v, c.n.dofs);
        s->stopped = c.wall[k] < 0 ? 0 : pushes(&rows[c.wall[k]], v, c.n.dofs);
        s->pinched = c.thing[k] < 0 ? 0 : s->thing.side * pushes(&rows[c.thing[k]], v, c.n.dofs) / s->thing.lever;
        int driven = elastic(l) ? d + 1 : d;
        double turned = c.turn[k] < 0 ? 0 : pushes(&rows[c.turn[k]], v, c.n.dofs);
        s->given = s->motor * l->ratio - rotor_of(l, s) * (v[driven] - c.n.v[driven]) / h -
                   l->rotor_damping * v[driven] + share(l->rotor_friction, turned, c.turn_up[k], c.turn_down[k]);
        s->speed = v[d];
        s->angle += h * v[d];
        if (elastic(l)) {
            s->rotor_speed = v[d + 1];
            s->rotor_angle += h * v[d + 1];
            s->passed = 0;
            for (int i = c.gear[k]; i < c.gear[k] + (l->backlash > 0 ? 2 : 1); i++)
                s->passed -= pushes(&rows[i], v, c.n.dofs);
        } else {
            s->rotor_speed = s->speed;
            s->rotor_angle = s->angle;
            /* Of what rubs only the losses of the gear are its own. */
            double others = share(l->friction + s->block + l->rotor_friction, s->rubbed, c.up[k], c.down[k]);
            s->passed = l->ratio != 0 ? s->given + s->rubbed - others : 0;
        }
    }
}

/* How the rotor of link k answers its motor; the matrix of `c` is factored. */
static void answers(const nh_link *l, const nh_bodies *b, const coming *c, double h, int k, double *inertia,
                    double *acceleration) {
    int driven = elastic(l) ? c->n.first[k] + 1 : c->n.first[k];
    double x[NH_DOFS] = {0};
    x[driven] = 1;
    solve(&c->n, x);
    *inertia = 1 / (x[driven] * l->ratio * l->ratio);
    *acceleration = l->ratio * (c->v[driven] - c->n.v[driven]) / h - b->link[k].motor / *inertia;
}

/* N m at the shaft that bring joint k to rest within the step and are no load of its gears. Of `inertia`, which its
 * motor feels, a part is none but the slope of what rubs: dry friction adds it to one place of the matrix, and so to
 * what answers there. A hand takes the blow of the link besides. Once the joint rests nothing of this is left. */
static double blow(const nh_link *l, const nh_link_state *s, const coming *c, double h, int k, double inertia) {
    int d = c->n.first[k];
    double slope = 0;
    if (c->rub[k] >= 0 && !elastic(l))
        answer(&c->rows[c->rub[k]], c->v[d], &slope);
    double stands = slope > 0 && s->block > 0 ? inertia : h * slope / (l->ratio * l->ratio);
    return stands * l->ratio * (c->v[d] - c->n.v[d]) / h;
}

/* `out` is for lending and may be NULL. */
static void feel(const nh_machine *m, const nh_bodies *b, double h, double *inertia, double *acceleration,
                 nh_lent *out) {
    /* Of these there is one: with two, most of the stack that Windows and a page give a program was gone. */
    coming c;
    bool leans[NH_LINKS] = {false};
    foresee(m, b, h, -1, &c);
    /* What is left in the matrix is what the last speeds were found with. */
    factor(&c.n);
    for (int k = 0; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        inertia[k] = acceleration[k] = 0;
        if (!moves(l) || l->ratio == 0)
            continue;
        answers(l, b, &c, h, k, &inertia[k], &acceleration[k]);
        if (!out)
            continue;
        double rests = 0;
        /* Behind a gear that gives way the motor feels the stop through the gear. */
        const int in_the_way[] = {c.wall[k], c.thing[k]};
        for (int i = 0; i < 2 && !elastic(l); i++) {
            const row *stop = in_the_way[i] < 0 ? NULL : &c.rows[in_the_way[i]];
            if (!stop || pushes(stop, c.v, c.n.dofs) == 0)
                continue;
            leans[k] = true;
            rests += stop->side * stop->start > 0 ? stop->start / l->ratio : 0;
        }
        out[k].load_inertia = inertia[k];
        out[k].load =
            leans[k] ? rests : inertia[k] * acceleration[k] - blow(l, &b->link[k], &c, h, k, inertia[k]) + rests;
    }
    /* What leans on something answers as if nothing were there, and pushes besides with what it leans on, which `load`
     * has. */
    for (int k = 0; k < m->links; k++) {
        if (!leans[k])
            continue;
        double load, pace;
        foresee(m, b, h, k, &c);
        factor(&c.n);
        answers(&m->link[k], b, &c, h, k, &load, &pace);
        out[k].load_inertia = load;
        out[k].load += load * pace - blow(&m->link[k], &b->link[k], &c, h, k, load);
    }
}

void nh_bodies_feel(const nh_machine *m, const nh_bodies *b, double h, double *inertia, double *acceleration) {
    feel(m, b, h, inertia, acceleration, NULL);
}

void nh_bodies_lend(const nh_machine *m, const nh_bodies *b, double h, nh_lent *out) {
    double inertia[NH_LINKS], acceleration[NH_LINKS];
    memset(out, 0, sizeof(nh_lent) * (size_t)m->links);
    feel(m, b, h, inertia, acceleration, out);
    for (int k = 0; k < m->links; k++) {
        out[k].inertia = inertia[k], out[k].torque = inertia[k] * acceleration[k];
        nh_bodies_shaft(m, b, k, &out[k].angle, &out[k].speed);
    }
}

void nh_bodies_take(nh_bodies *b, double h, int link, const nh_lent *lent, double speed) {
    nh_bodies_motor(b, link, lent->inertia * ((speed - lent->speed) / h) - lent->torque);
}

/* ------------------------------------------------------------------ the rest */

size_t nh_bodies_size(const nh_machine *m) {
    return rods_at(m) + sizeof(double) * (size_t)m->rods;
}

static bool unit(const double *a, int n) {
    double sum = 0;
    for (int i = 0; i < n; i++)
        sum += a[i] * a[i];
    return fabs(sum - 1) < 1e-9;
}

const char *nh_bodies_check(const nh_machine *m) {
    if (m->links < 0 || m->links > NH_LINKS)
        return "more links than there is room for";
    int free = 0, belts = 0;
    for (int k = 0; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        if (l->parent < -1 || l->parent >= k)
            return "a link comes before the one that carries it";
        if (!unit(l->turn, 4))
            return "a rotation is not a unit quaternion";
        if (moves(l) && !unit(l->axis, 3))
            return "an axis is not a unit vector";
        if (l->joint == NH_FREE && l->parent >= 0)
            return "only a link that hangs on nothing can be free";
        free += l->joint == NH_FREE;
        if (!(l->mass >= 0 && l->damping >= 0 && l->friction >= 0 && l->spring >= 0 && l->rotor >= 0 &&
              l->stiffness >= 0 && l->gear_damping >= 0 && l->backlash >= 0 && l->rotor_friction >= 0 &&
              l->rotor_damping >= 0))
            return "a mass, a stiffness or a friction is negative";
        if (moves(l) && l->ratio != 0 &&
            !(l->efficiency > 0 && l->efficiency <= 1 && isfinite(l->efficiency_back) && l->efficiency_back <= 1))
            return "an efficiency is not above 0 and up to 1";
        if (elastic(l) && !(l->rotor > 0))
            return "a rotor behind an elastic gear has no inertia";
        if (moves(l) && l->lower < l->upper && !(l->stop_stiffness > 0 && l->stop_damping >= 0))
            return "a stop is not stiff";
        belts += belted(l);
        for (int i = 0; i < NH_OVER; i++) {
            if (l->by[i] == 0)
                continue;
            int p = l->parent;
            while (p >= 0 && p != l->over[i])
                p = m->link[p].parent;
            if (p < 0 || !moves(&m->link[p]) || !elastic(l) || !isfinite(l->by[i]))
                return "a belt runs over a joint that does not carry the one it moves, or is rigid";
        }
    }
    if (m->rods < 0 || m->rods + belts > NH_TIES)
        return "more rods than there is room for";
    for (int i = 0; i < m->rods; i++) {
        const nh_rod *r = &m->rod[i];
        for (int e = 0; e < 2; e++)
            if (r->link[e] < -1 || r->link[e] >= m->links)
                return "a rod is on no link";
        if (r->link[0] == r->link[1] || !(r->length > 0 && r->stiffness > 0 && r->damping >= 0))
            return "a rod holds a link on itself, or has no length or no stiffness";
    }
    if (free * 5 + m->links * 2 > NH_DOFS)
        return "more free links than there is room for";
    if (m->pads < 0 || m->blocks < 0)
        return "less than no pads";
    for (int k = 0; k < m->pads; k++) {
        const nh_pad *p = &m->pad[k];
        if (p->link < -1 || p->link >= m->links)
            return "a pad is on no link";
        if (!(p->radius >= 0 && p->friction >= 0 && p->stiffness > 0 && p->damping >= 0))
            return "a pad has a negative size or friction, or gives way without a force";
    }
    for (int k = 0; k < m->blocks; k++) {
        const nh_block *q = &m->block[k];
        if (q->link < -1 || q->link >= m->links)
            return "a block is on no link";
        if (!unit(q->turn, 4))
            return "a rotation is not a unit quaternion";
        bool plane = q->half[0] == 0 && q->half[1] == 0 && q->half[2] == 0;
        if (!plane && !(q->half[0] > 0 && q->half[1] > 0 && q->half[2] > 0))
            return "a block has an edge without a length";
        if (q->round && (plane || q->half[0] != q->half[1]))
            return "a cylinder is not round";
    }
    return NULL;
}

void nh_bodies_place(const nh_machine *m, nh_bodies *b, int link, double angle, double speed) {
    nh_link_state *s = &b->link[link];
    if (!moves(&m->link[link]))
        return;
    s->angle = angle;
    s->speed = speed;
    for (int k = link; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        if (k != link && !belted(l))
            continue;
        b->link[k].rotor_angle = b->link[k].angle + over_angle(l, b);
        b->link[k].rotor_speed = b->link[k].speed + over_speed(l, b);
    }
}

void nh_bodies_put(const nh_machine *m, nh_bodies *b, int link, const double at[3], const double turn[4]) {
    nh_link_state *s = &b->link[link];
    if (m->link[link].joint != NH_FREE)
        return;
    memcpy(s->at, at, sizeof s->at);
    memcpy(s->turn, turn, sizeof s->turn);
    memset(s->velocity, 0, sizeof s->velocity);
    memset(s->spin, 0, sizeof s->spin);
}

void nh_bodies_start(const nh_machine *m, nh_bodies *b) {
    memset(b, 0, nh_bodies_size(m));
    b->links = m->links;
    for (int k = 0; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        double angle = 0;
        if (l->lower < l->upper)
            angle = l->lower > 0 ? l->lower : l->upper < 0 ? l->upper : 0;
        nh_bodies_place(m, b, k, angle, 0);
        b->link[k].rotor = l->rotor;
        memcpy(b->link[k].at, l->at, sizeof l->at);
        memcpy(b->link[k].turn, l->turn, sizeof l->turn);
    }
}

void nh_bodies_motor(nh_bodies *b, int link, double newton_metres) {
    b->link[link].motor = newton_metres;
}

void nh_bodies_rotor(nh_bodies *b, int link, double kgm2) {
    b->link[link].rotor = positive(kgm2);
}

void nh_bodies_block(nh_bodies *b, int link, double newton_metres) {
    b->link[link].block = positive(newton_metres);
}

void nh_bodies_push(nh_bodies *b, int link, const double force[3], const double point[3], const double moment[3]) {
    nh_link_state *s = &b->link[link];
    memcpy(s->force, force, sizeof s->force);
    memcpy(s->point, point, sizeof s->point);
    memcpy(s->moment, moment, sizeof s->moment);
}

void nh_bodies_twist(nh_bodies *b, int link, double newton_metres) {
    b->link[link].twist = newton_metres;
}

void nh_bodies_load(nh_bodies *b, int link, double mass, const double at[3]) {
    b->link[link].load = positive(mass);
    memcpy(b->link[link].load_at, at, sizeof b->link[link].load_at);
}

void nh_bodies_pinch(nh_bodies *b, int link, const nh_thing *thing) {
    b->link[link].thing = *thing;
}

double nh_bodies_fine(const nh_machine *m, const nh_bodies *b, double longest) {
    double fine = longest;
    bool known = false;
    moment n;
    for (int k = 0; k < m->links; k++) {
        const nh_link_state *s = &b->link[k];
        /* Twice as far as it gets in the longest step: until then it may get faster. */
        if (!s->thing.side || s->thing.side * (s->angle - s->thing.angle) > 2 * longest * fabs(s->speed))
            continue;
        if (!known)
            look(m, b, &n);
        known = true;
        double fast = swing(&n, s, k);
        fine = fast * fine > NH_SWING ? NH_SWING / fast : fine;
    }
    return fine;
}

void nh_bodies_shaft(const nh_machine *m, const nh_bodies *b, int link, double *angle, double *speed) {
    *angle = b->link[link].rotor_angle * m->link[link].ratio + m->link[link].shift;
    *speed = b->link[link].rotor_speed * m->link[link].ratio;
}

double nh_bodies_rod(const nh_machine *m, const nh_bodies *b, int rod) {
    return ((const double *)((const char *)b + rods_at(m)))[rod];
}

void nh_bodies_touch(const nh_machine *m, const nh_bodies *b, int pad, int block, double force[3]) {
    force[0] = force[1] = force[2] = 0;
    for (int q = block < 0 ? 0 : block; q < (block < 0 ? m->blocks : block + 1); q++)
        for (int i = 0; i < 3; i++)
            force[i] += force_of(m, b, pad, q)[i];
}

double nh_bodies_press(const nh_machine *m, const nh_bodies *b, int pad, int block) {
    return force_of(m, b, pad, block)[3];
}

void nh_bodies_poses(const nh_machine *m, const nh_bodies *b, double (*at)[3], double (*turn)[4]) {
    moment n;
    poses(m, b, &n);
    memcpy(at, n.at, sizeof(double[3]) * (size_t)m->links);
    memcpy(turn, n.turn, sizeof(double[4]) * (size_t)m->links);
}

int nh_bodies_acceleration(const nh_machine *m, const nh_bodies *b, double *out) {
    moment n;
    double x[NH_DOFS];
    look(m, b, &n);
    for (int i = 0; i < n.dofs; i++) {
        x[i] = -n.bias[i];
        for (int j = i; j >= 0; j = n.before[j])
            n.h[i][j] = n.m[i][j];
    }
    for (int k = 0; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        const nh_link_state *s = &b->link[k];
        int d = n.first[k];
        if (!moves(l))
            continue;
        x[elastic(l) ? d + 1 : d] += s->motor * l->ratio;
        x[d] -= l->spring * (s->angle - l->rest) + l->damping * s->speed;
        if (!elastic(l))
            x[d] -= l->rotor_damping * s->speed;
        if (elastic(l)) {
            double ahead = s->rotor_angle - s->angle - over_angle(l, b), half = 0.5 * l->backlash, passed = 0;
            double off = ahead > half ? ahead - half : ahead < -half ? ahead + half : 0;
            if (off != 0 || half == 0) {
                passed = l->stiffness * off + l->gear_damping * (s->rotor_speed - s->speed - over_speed(l, b));
                /* It pushes, but it does not stick. */
                if (half > 0 && passed * off < 0)
                    passed = 0;
            }
            x[d] += passed;
            for (int i = 0; i < NH_OVER; i++)
                x[l->by[i] != 0 ? n.first[l->over[i]] : d] += l->by[i] * passed;
            x[d + 1] -= passed + l->rotor_damping * s->rotor_speed;
        }
    }
    for (int i = 0; i < m->rods; i++) {
        const nh_rod *r = &m->rod[i];
        double way[NH_DOFS], longer = drawn(m, &n, i, way);
        double pull = r->stiffness * longer + r->damping * along(way, n.v, n.dofs);
        for (int d = 0; d < n.dofs; d++)
            x[d] -= pull * way[d];
    }
    factor(&n);
    solve(&n, x);
    memcpy(out, x, sizeof(double) * (size_t)n.dofs);
    return n.dofs;
}

void nh_bodies_energy(const nh_machine *m, const nh_bodies *b, double *kinetic, double *potential) {
    moment n;
    double mv[NH_DOFS], none[NH_DOFS] = {0};
    look(m, b, &n);
    times(&n, none, n.v, mv);
    *kinetic = *potential = 0;
    for (int i = 0; i < n.dofs; i++)
        *kinetic += 0.5 * mv[i] * n.v[i];
    for (int p = 0; p < m->pads; p++)
        for (int q = 0; q < m->blocks; q++) {
            double out[3], where[3], deep = m->pad[p].link == m->block[q].link ? 0 : depth(m, &n, p, q, out, where);
            *potential += deep > 0 ? 0.5 * m->pad[p].stiffness * deep * deep : 0;
        }
    for (int i = 0; i < m->rods; i++) {
        double way[NH_DOFS], longer = drawn(m, &n, i, way);
        *potential += 0.5 * m->rod[i].stiffness * longer * longer;
    }
    for (int k = 0; k < m->links; k++) {
        const nh_link *l = &m->link[k];
        const nh_link_state *s = &b->link[k];
        *potential -= dot(m->gravity, n.body[k].moment) + n.body[k].mass * dot(m->gravity, n.origin[k]);
        if (!moves(l))
            continue;
        double off = s->angle - l->rest;
        *potential += 0.5 * l->spring * off * off;
        if (elastic(l)) {
            double ahead = positive(fabs(s->rotor_angle - s->angle - over_angle(l, b)) - 0.5 * l->backlash);
            *potential += 0.5 * l->stiffness * ahead * ahead;
        }
    }
}
