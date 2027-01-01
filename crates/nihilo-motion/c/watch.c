/* watch.c - plays a plan to the machine `watched`. crates/nihilo-motion/src/watch.rs asks.
 *
 * Doubles on standard input: how many steps; from one sample to the next; the first and the last of the steps that are
 * told; how many goals, moments, acts, places and pushes; and those, each beginning with its time, a place with the
 * link that stands there when it begins. The answer: SAMPLE numbers for each joint, seven for the base and for each
 * other link that is free, and how many pads press on something, each with its pad, its block and newtons, in each
 * sample; then for each joint what it was beyond; steps that were not solved to the end; nanoseconds of the clock on
 * the wall for all of it. */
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

/* A pad against a block: indices and newtons. */
static void tell_touching(FILE *answer, const nh_machine *m, const nh_bodies *b) {
    double all[NH_TOUCHING][3], count = 0;
    for (int pad = 0; pad < m->pads; pad++) {
        for (int block = 0; block < m->blocks; block++) {
            const double newtons = nh_bodies_press(m, b, pad, block);
            if (newtons > 0 && count < NH_TOUCHING) {
                double *one = all[(int)count++];
                one[0] = pad, one[1] = block, one[2] = newtons;
            }
        }
    }
    fwrite(&count, sizeof count, 1, answer);
    fwrite(all, sizeof all[0], (size_t)count, answer);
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
    const double *head = numbers(9);
    const int64_t steps = (int64_t)head[0], every = (int64_t)head[1], from = (int64_t)head[2], to = (int64_t)head[3];
    const size_t goals = (size_t)head[4], moments = (size_t)head[5], stops = (size_t)head[6], places = (size_t)head[7],
                 pushes = (size_t)head[8], row = (size_t)w->joints + 1;
    const double *goal = numbers(goals * row), *way = numbers(moments * row), *stop = numbers(stops * 2);
    const double *place = numbers(places * 8), *push = numbers(pushes * 8);
    nh_watch_state *s = malloc(nh_watch_size(w));
    if (!s)
        return 1;
    nh_watch_start(w, s);
    for (const double *p = place; p < place + places * 8; p += 8)
        nh_bodies_put(w->machine, &s->bodies, (int)p[0], p + 1, p + 4);
    size_t next = 0, seen = 0, stopped = 0, pushed = 0;
    const double begun = nanoseconds();
    for (int64_t i = 0; i <= steps; i++) {
        const double time = nh_watch_time(w, s) + 1e-9;
        for (; stopped < stops && stop[stopped * 2] <= time; stopped++)
            nh_watch_stop(w, s, stop[stopped * 2 + 1] != 0);
        for (; pushed < pushes && push[pushed * 8] <= time; pushed++)
            nh_watch_push(s, (int)push[pushed * 8 + 1], push + pushed * 8 + 2, push + pushed * 8 + 5);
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
                const double out[] = {l->angle, l->speed, m->torque, m->volts,  m->amps,
                                      m->place, m->speed, m->ahead,  l->passed, m->warm};
                fwrite(out, sizeof out, 1, answer);
            }
            double at[NH_LINKS][3], turn[NH_LINKS][4];
            nh_bodies_poses(w->machine, &s->bodies, at, turn);
            for (int i = 0; i < w->machine->links; i++) {
                if (i && w->machine->link[i].joint != NH_FREE)
                    continue;
                fwrite(at[i], sizeof at[i], 1, answer);
                fwrite(turn[i], sizeof turn[i], 1, answer);
            }
            tell_touching(answer, w->machine, &s->bodies);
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
