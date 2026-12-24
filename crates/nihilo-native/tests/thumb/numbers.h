/* numbers.h - calculations whose results are the same on every computer, printed line by line. All that a
 * small core has no instruction for is in it. NaNs are printed as one. */
#include <stdint.h>

void put(const char *text);

static void hex(uint64_t v) {
    char text[18] = {0};
    for (int i = 0; i < 16; i++)
        text[i] = "0123456789abcdef"[v >> (60 - 4 * i) & 15];
    text[16] = ' ';
    put(text);
}
static void real(double v) {
    union {
        double d;
        uint64_t u;
    } all = {v};
    hex(v != v ? 0x7ff8000000000000 : all.u);
}
static void small(float v) {
    union {
        float f;
        uint32_t u;
    } all = {v};
    hex(v != v ? 0x7fc00000 : all.u);
}

static volatile const int64_t whole[] = {1,  7,  -9, 0x7fffffff, -0x7fffffff, 0x123456789abcdef, -0x3333333333333,
                                         10, 640};
static volatile const double reals[] = {0.0,     1.0,   -2.5,     3.141592653589793, 1e-3,
                                        6.02e23, -1e30, 0x1p-130, 123456.789,        1.0 / 3};
#define COUNT(list) (int)(sizeof(list) / sizeof(list)[0])

static void integers(int64_t a, int64_t b) {
    int32_t c = (int32_t)a, d = (int32_t)b;
    hex((uint64_t)(a / b)), hex((uint64_t)(a % b)), hex((uint64_t)a / (uint64_t)b), hex((uint64_t)a % (uint64_t)b);
    hex((uint64_t)a * (uint64_t)b), hex((uint64_t)a << (b & 63)), hex((uint64_t)a >> (b & 63));
    hex((uint64_t)(a >> (b & 63)));
    if (d)
        hex((uint32_t)(c / d)), hex((uint32_t)(c % d)), hex((uint32_t)c / (uint32_t)d), hex((uint32_t)c % (uint32_t)d);
    hex((uint64_t)__builtin_clzll((uint64_t)a)), hex((uint64_t)__builtin_ctzll((uint64_t)a));
    hex((uint64_t)__builtin_popcountll((uint64_t)a));
    real((double)a), real((double)(uint64_t)a), real(c), real((uint32_t)c);
    small((float)a), small((float)(uint64_t)a), small((float)c), small((float)(uint32_t)c);
    put("\n");
}

static void numbers(double a, double b) {
    float c = (float)a, d = (float)b;
    real(a + b), real(a - b), real(a * b), real(a / b), real(c);
    hex((uint64_t)((a < b) | (a <= b) << 1 | (a > b) << 2 | (a >= b) << 3 | (a == b) << 4 | (a != b) << 5));
    double none = b - b + (a / a - a / a) * (b * 0); /* NaN if a is 0 */
    hex((uint64_t)((none < b) | (none >= b) << 1 | (none != none) << 2 | __builtin_isunordered(none, b) << 3));
    small(c + d), small(c - d), small(c * d), small(c / d), small(__builtin_sqrtf(c)), small(__builtin_fmaf(c, d, c));
    hex((uint64_t)((c < d) | (c <= d) << 1 | (c > d) << 2 | (c >= d) << 3 | (c == d) << 4 | (c != d) << 5));
    if (a > -1e9 && a < 1e9)
        hex((uint64_t)(int64_t)a), hex((uint32_t)(int32_t)a), hex((uint64_t)(int64_t)c), hex((uint32_t)(int32_t)c);
    if (a >= 0 && a < 4e9)
        hex((uint64_t)a), hex((uint32_t)a), hex((uint64_t)c), hex((uint32_t)c);
    put("\n");
}

static void all_numbers(void) {
    for (int i = 0; i < COUNT(whole); i++)
        for (int k = 0; k < COUNT(whole); k++)
            integers(whole[i], whole[k]);
    for (int i = 0; i < COUNT(reals); i++)
        for (int k = 0; k < COUNT(reals); k++)
            numbers(reals[i], reals[k]);
}
