/* watch.c - plays a plan to the machine `watched`. crates/nihilo-motion/src/watch.rs asks.
 *
 * Doubles on standard input: how many steps; from one sample to the next; the first and the last of the steps that are
 * told; how many goals, moments and acts; and those, each beginning with its time. The answer: SAMPLE numbers for each
 * joint and seven for the base in each sample; then for each joint what it was beyond; steps that were not solved to
 * the end; nanoseconds of the clock on the wall for all of it. */
#include "nh_watch.h"

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

extern const nh_watch watched;

#ifdef _WIN32
/* The numbers as they are: see crates/nihilo-native/rt/windows/stdio.h. */
#define QUESTION nh_binary(0)
#define ANSWER nh_binary(1)
#else
#define QUESTION stdin
#define ANSWER stdout
#endif

static FILE *question;

static double *numbers(size_t count) {
    double *out = malloc((count ? count : 1) * sizeof *out);
    if (!out || fread(out, sizeof *out, count, question) != count) {
        fprintf(stderr, "the question is not complete\n");
        exit(1);
    }
    return out;
}

static double nanoseconds(void) {
    struct timespec t;
    timespec_get(&t, TIME_UTC);
    return (double)t.tv_sec * 1e9 + (double)t.tv_nsec;
}

int main(void) {
    question = QUESTION;
    FILE *answer = ANSWER;
    const nh_watch *w = &watched;
    const char *wrong = nh_watch_check(w);
    if (wrong) {
        fprintf(stderr, "%s\n", wrong);
        return 1;
    }
    const double *head = numbers(7);
    const int64_t steps = (int64_t)head[0], every = (int64_t)head[1], from = (int64_t)head[2], to = (int64_t)head[3];
    const size_t goals = (size_t)head[4], moments = (size_t)head[5], stops = (size_t)head[6],
                 row = (size_t)w->joints + 1;
    const double *goal = numbers(goals * row), *way = numbers(moments * row), *stop = numbers(stops * 2);
    nh_watch_state *s = malloc(nh_watch_size(w));
    if (!s)
        return 1;
    nh_watch_start(w, s);
    size_t next = 0, seen = 0, stopped = 0;
    const double begun = nanoseconds();
    for (int64_t i = 0; i <= steps; i++) {
        const double time = nh_watch_time(w, s) + 1e-9;
        for (; stopped < stops && stop[stopped * 2] <= time; stopped++)
            nh_watch_stop(w, s, stop[stopped * 2 + 1] != 0);
        for (; next < goals && goal[next * row] <= time; next++)
            nh_watch_go(w, s, goal + next * row + 1);
        while (seen + 1 < moments && way[(seen + 1) * row] <= time)
            seen++;
        for (int j = 0; j < w->joints && moments; j++) {
            const double *one = way + seen * row, *two = seen + 1 < moments ? one + row : one;
            const double span = two[0] - one[0],
                         speed = span > 0 && time >= one[0] ? (two[j + 1] - one[j + 1]) / span : 0;
            nh_watch_lead(w, s, j, one[j + 1] + speed * (time - one[0]), speed);
        }
        if (i >= from && i <= to && (i - from) % every == 0) {
            for (int j = 0; j < w->joints; j++) {
                const nh_watch_joint_state *m = &s->joint[j];
                const nh_link_state *l = &s->bodies.link[w->joint[j].link];
                const double out[] = {l->angle, l->speed, m->torque, m->volts,      m->amps,
                                      m->place, m->speed, m->ahead,  m->inside.warm};
                fwrite(out, sizeof out, 1, answer);
            }
            double at[NH_LINKS][3], turn[NH_LINKS][4];
            nh_bodies_poses(w->machine, &s->bodies, at, turn);
            fwrite(at[0], sizeof at[0], 1, answer);
            fwrite(turn[0], sizeof turn[0], 1, answer);
        }
        if (i < steps)
            nh_watch_step(w, s);
    }
    const double took = nanoseconds() - begun, unsolved = s->bodies.unsolved;
    for (int j = 0; j < w->joints; j++)
        fwrite(s->joint[j].beyond, sizeof s->joint[j].beyond, 1, answer);
    fwrite(&unsolved, sizeof unsolved, 1, answer);
    fwrite(&took, sizeof took, 1, answer);
    return fflush(answer) ? 1 : 0;
}
