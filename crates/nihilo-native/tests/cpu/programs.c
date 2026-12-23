/* The kind of code compilers make of real programs. Every part writes its result
 * out, and a referee runs the same image. */
#include "firmware.h"

static uint32_t seed = 12345;
static uint32_t random32(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    return seed ^= seed << 5;
}

/* ----------------------------------------------------------------- sorting */

static int32_t numbers[200];

static void quicksort(int32_t *a, int n) {
    while (n > 1) {
        int32_t pivot = a[n / 2];
        int i = 0, j = n - 1;
        while (i <= j) {
            while (a[i] < pivot)
                i++;
            while (a[j] > pivot)
                j--;
            if (i <= j) {
                int32_t t = a[i];
                a[i++] = a[j];
                a[j--] = t;
            }
        }
        quicksort(a, j + 1);
        a += i;
        n -= i;
    }
}

static void insertion16(int16_t *a, int n) {
    for (int i = 1; i < n; i++) {
        int16_t v = a[i];
        int j = i;
        for (; j > 0 && a[j - 1] > v; j--)
            a[j] = a[j - 1];
        a[j] = v;
    }
}

static void sorting(void) {
    for (int i = 0; i < 200; i++)
        numbers[i] = (int32_t)random32() >> (i % 24);
    quicksort(numbers, 200);
    put(numbers, sizeof numbers);
    int16_t small[64];
    for (int i = 0; i < 64; i++)
        small[i] = (int16_t)random32();
    insertion16(small, 64);
    put(small, sizeof small);
}

/* --------------------------------------------------------------- checksums */

static const uint32_t nibbles[16] = {
    0x00000000, 0x1db71064, 0x3b6e20c8, 0x26d930ac, 0x76dc4190, 0x6b6b51f4, 0x4db26158, 0x5005713c,
    0xedb88320, 0xf00f9344, 0xd6d6a3e8, 0xcb61b38c, 0x9b64c2b0, 0x86d3d2d4, 0xa00ae278, 0xbdbdf21c,
};

uint32_t crc32(const uint8_t *p, uint32_t n) {
    uint32_t c = ~0u;
    while (n--) {
        c ^= *p++;
        c = c >> 4 ^ nibbles[c & 15];
        c = c >> 4 ^ nibbles[c & 15];
    }
    return ~c;
}
static uint16_t crc16(const uint8_t *p, uint32_t n) {
    uint16_t c = 0xffff;
    while (n--) {
        c ^= (uint16_t)(*p++ << 8);
        for (int i = 0; i < 8; i++)
            c = (uint16_t)(c & 0x8000 ? c << 1 ^ 0x1021 : c << 1);
    }
    return c;
}

static void checksums(void) {
    uint32_t out[3] = {crc32((const uint8_t *)numbers, sizeof numbers), crc16((const uint8_t *)numbers, 300), 0};
    /* The image itself: the first KiB of it. */
    out[2] = crc32((const uint8_t *)0x10000, 1024);
    put(out, sizeof out);
}

/* -------------------------------------------------------------- arithmetic */

static double root(double v) {
    double r = v;
    for (int i = 0; i < 12; i++)
        r = (r + v / r) * 0.5;
    return r;
}

static void floats(void) {
    double sum = 0;
    float series = 0;
    for (int i = 1; i < 12; i++) {
        sum += root((double)i) / (double)(i * i);
        series += 1.0f / (float)i;
    }
    put(&sum, sizeof sum);
    put(&series, sizeof series);
    int32_t whole = (int32_t)(sum * 1000.0);
    put(&whole, sizeof whole);
}

static void wide(void) {
    uint64_t a = 0x123456789abcdefull;
    int64_t b = -987654321098765ll;
    for (int i = 0; i < 10; i++) {
        uint32_t r = random32();
        a = a * 6364136223846793005ull + r;
        b = b / (int32_t)(r | 1) + (int64_t)(a >> (r & 63));
        a ^= (uint64_t)b % ((r >> 8) + 1);
        put(&a, sizeof a);
        put(&b, sizeof b);
    }
    for (int i = 0; i < 20; i++) {
        int32_t n = (int32_t)random32(), d = (int32_t)random32() >> (i + 8);
        d = d ? d : 7;
        int32_t out[4] = {n / d, n % d, (int32_t)((uint32_t)n / (uint32_t)d), (int32_t)((uint32_t)n % (uint32_t)d)};
        put(out, sizeof out);
    }
}

/* ------------------------------------------------------------- interpreter */

enum { PUSH, ADD, SUB, MUL, DUP, SWAP, OVER, JNZ, DROP, STORE, FETCH, NEG, OUT, HALT };

/* Factorials and Fibonacci numbers on a stack machine. */
static const int8_t code[] = {
    PUSH,           1,    PUSH, 10, /* accumulator, counter */
    /* 4: */ DUP,   PUSH, 0,    STORE, SWAP, PUSH, 0,    FETCH, MUL,  DUP, OUT,   SWAP, PUSH, 1, SUB,   DUP, JNZ,
    4 - 22,
    /* 22: */ DROP, DROP, PUSH, 0,     PUSH, 1,    PUSH, 20,    PUSH, 3,   STORE,
    /* 33: */ DUP,  OUT,  SWAP, OVER,  ADD,  PUSH, 3,    FETCH, PUSH, 1,   SUB,   DUP,  PUSH, 3, STORE, JNZ, 33 - 50,
    /* 50: */ NEG,  OUT,  HALT,
};

static void machine(void) {
    int32_t stack[8] = {0}, memory[4] = {0}, *s = stack;
    for (const int8_t *pc = code;;) {
        switch (*pc++) {
        case PUSH:
            *++s = *pc++;
            break;
        case ADD:
            s--;
            s[0] += s[1];
            break;
        case SUB:
            s--;
            s[0] -= s[1];
            break;
        case MUL:
            s--;
            s[0] *= s[1];
            break;
        case DUP:
            s[1] = s[0];
            s++;
            break;
        case SWAP: {
            int32_t t = s[0];
            s[0] = s[-1];
            s[-1] = t;
            break;
        }
        case OVER:
            s[1] = s[-1];
            s++;
            break;
        case JNZ: {
            int8_t by = *pc++;
            if (*s--)
                pc += by;
            break;
        }
        case DROP:
            s--;
            break;
        case STORE:
            memory[s[0] & 3] = s[-1];
            s -= 2;
            break;
        case FETCH:
            s[0] = memory[s[0] & 3];
            break;
        case NEG:
            s[0] = -s[0];
            break;
        case OUT:
            put(s, 4);
            s--;
            break;
        default:
            return;
        }
    }
}

/* ------------------------------------------------- pointers and structures */

typedef struct node {
    struct node *next;
    int16_t weight;
    uint8_t name[5];
    int8_t sign : 3;
    uint8_t rest : 5;
} node;

static node nodes[24];
static int (*operations[4])(int, int);

static int op_add(int a, int b) {
    return a + b;
}
static int op_shift(int a, int b) {
    return a >> (b & 7);
}
static int op_mix(int a, int b) {
    return (a ^ b) * 31;
}
static int op_deep(int a, int b) {
    return b <= 0 ? a : op_deep(b, a % b);
}

static void structures(void) {
    node *head = NULL;
    for (int i = 0; i < 24; i++) {
        node n = {.next = head, .weight = (int16_t)random32(), .sign = (int8_t)((int)(random32() & 7) - 4)};
        memcpy(n.name, "node", 5);
        n.name[4] = (uint8_t)(random32() | 1);
        n.rest = random32() & 31;
        nodes[i] = n;
        head = &nodes[i];
    }
    operations[0] = op_add;
    operations[1] = op_shift;
    operations[2] = op_mix;
    operations[3] = op_deep;
    int32_t total = 0;
    for (node *n = head; n; n = n->next) {
        total = operations[(uint8_t)n->weight & 3](total, n->weight + n->sign - n->rest + n->name[4]);
        put(&total, sizeof total);
    }
    uint8_t many[77];
    memset(many, 0x5a, sizeof many);
    memcpy(many + 3, "a text that is longer than a word", 33);
    memcpy(many + 40, many + 1, 30);
    put(many, sizeof many);
}

int main(void) {
    sorting();
    checksums();
    floats();
    wide();
    machine();
    structures();
    return 42;
}
