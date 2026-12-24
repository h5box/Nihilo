/* Carries out what lower.rs made of the instructions of a program and writes down the registers
 * before each of them. thumb_steps.rs puts the functions in and defines the numbers. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "nh_thumb.h"

/* As in the log: r0 to lr, pc, N to V, Q, GE, FPSCR, the monitor, s0 to s31. */
typedef struct machine {
    uint32_t x[15], pc, f[8], s[32];
} machine;
extern machine m;
extern uint8_t code[CODE_SIZE], data[DATA_SIZE];

_Noreturn static inline void bad(const char *what, uint32_t arg) {
    fprintf(stderr, "at %#x: %s %#x\n", m.pc, what, arg);
    exit(1);
}
static inline uint8_t *place(uint32_t at, uint32_t bytes, int aligned) {
    if (aligned && at % bytes)
        bad("not aligned", at);
    if (at - CODE_BASE <= CODE_SIZE - bytes)
        return code + (at - CODE_BASE);
    if (at - DATA_BASE <= DATA_SIZE - bytes)
        return data + (at - DATA_BASE);
    if (at - STACK_BASE <= STACK_SIZE - bytes) {
        static uint8_t stack[STACK_SIZE];
        return stack + (at - STACK_BASE);
    }
    bad("no memory", at);
}
static inline uint32_t load(uint32_t at, uint32_t bytes, int is_signed, int aligned) {
    uint32_t v = 0;
    memcpy(&v, place(at, bytes, aligned), bytes);
    uint32_t up = 32 - 8 * bytes;
    return is_signed ? (uint32_t)((int32_t)(v << up) >> up) : v;
}
static inline void store(uint32_t at, uint32_t v, uint32_t bytes, int aligned) {
    memcpy(place(at, bytes, aligned), &v, bytes);
}

#ifdef MAIN
machine m;
uint8_t code[CODE_SIZE], data[DATA_SIZE];
extern void (*const steps[])(void);

static void get(const char *name, void *to, size_t size) {
    FILE *f = fopen(name, "rb");
    if (!f || fread(to, 1, size, f) != size)
        bad("cannot read a file", 0);
    fclose(f);
}

int main(int count, char **args) {
    if (count != 5)
        return 2;
    get(args[1], &m, sizeof m);
    get(args[2], code, sizeof code);
    get(args[3], data, sizeof data);
    FILE *out = fopen(args[4], "wb");
    for (;;) {
        fwrite(&m, sizeof m, 1, out);
        uint32_t at = (m.pc - CODE_BASE) / 2;
        if (at >= CODE_SIZE / 2 || m.pc % 2 || !steps[at])
            break;
        steps[at]();
    }
    return fclose(out) != 0;
}
#endif
