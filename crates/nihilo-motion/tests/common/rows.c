/* Does to the machine `watched` what the lines on standard input say, and prints the row that a page gets. */
#include "nh_watch.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern const nh_watch watched;

static double number(void) {
    char word[64];
    if (scanf("%63s", word) != 1)
        exit(1);
    return strtod(word, NULL);
}

int main(void) {
    const char *wrong = nh_watch_check(&watched);
    if (wrong) {
        printf("%s\n", wrong);
        return 0;
    }
    nh_watch_state *s = malloc(nh_watch_size(&watched));
    float *row = malloc(nh_watch_row(&watched) * sizeof *row);
    if (!s || !row)
        return 1;
    nh_watch_start(&watched, s);
    char what[32];
    while (scanf("%31s", what) == 1) {
        if (!strcmp(what, "start")) {
            nh_watch_start(&watched, s);
        } else if (!strcmp(what, "go")) {
            double to[NH_WATCHED];
            for (int i = 0; i < watched.joints; i++)
                to[i] = number();
            nh_watch_go(&watched, s, to);
        } else if (!strcmp(what, "stop")) {
            nh_watch_stop(&watched, s, number() != 0);
        } else if (!strcmp(what, "push")) {
            double x[7];
            for (int i = 0; i < 7; i++)
                x[i] = number();
            nh_watch_push(s, (int)x[0], &x[1], &x[4]);
        } else if (!strcmp(what, "step")) {
            for (int n = (int)number(); n > 0; n--)
                nh_watch_step(&watched, s);
        } else if (!strcmp(what, "row")) {
            nh_watch_tell(&watched, s, row);
            for (int i = 0; i < nh_watch_row(&watched); i++)
                printf("%.9g ", row[i]);
            printf("\n");
        } else {
            return 1;
        }
    }
    free(row);
    free(s);
    return 0;
}
