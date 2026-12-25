/* Many calculations with doubles, and one number in which all results have a part. The program on the chip and
 * one for the computer that runs the test have it from here, and have to agree. */
#include <math.h>
#include <stdint.h>
#include <string.h>

static uint64_t numbers_seed;
static uint64_t any(void) {
    numbers_seed ^= numbers_seed << 13;
    numbers_seed ^= numbers_seed >> 7;
    numbers_seed ^= numbers_seed << 17;
    return numbers_seed;
}

/* Exponents near each other, few bits now and then for results that lie in the middle, and special values.
 * No subnormal numbers: the chip counts them as zeros. */
static double operand(void) {
    static const uint64_t special[] = {0, 1, 0x7ff, 0x3ff, 0x7fe};
    uint64_t bits = any(), kind = any() % 64, v;
    uint64_t fraction = bits & 0xfffffffffffffull;
    fraction &= kind % 4 == 1 ? ~0ull << (any() % 52) : ~0ull;
    if (kind == 0)
        v = special[any() % 5] << 52;
    else if (kind < 6)
        v = (1 + any() % 2046) << 52 | fraction;
    else
        v = (1023 - 30 + any() % 60) << 52 | fraction;
    v |= bits & 1ull << 63;
    double x;
    memcpy(&x, &v, sizeof x);
    return x;
}

static uint64_t sum;
static void part(uint64_t v) {
    sum = (sum ^ v) * 0x100000001b3ull;
    sum ^= sum >> 29;
}
static void result(double x) {
    uint64_t v;
    memcpy(&v, &x, sizeof v);
    double size = fabs(x);
    if (x != x) /* the sign and the bits of a NaN are nobody's promise */
        v = 1;
    else if (size <= 2.2250738585072014e-308) /* nor is what comes out below the normal numbers */
        v = 0;
    part(v);
}

static uint64_t numbers(int n) {
    numbers_seed = 0x9e3779b97f4a7c15ull;
    sum = 1;
    while (n--) {
        double a = operand(), b = operand();
        result(a + b);
        result(a - b);
        result(a * b);
        result(a / b);
        result(sqrt(fabs(a)));
        part((uint64_t)(a < b) | (uint64_t)(a <= b) << 1 | (uint64_t)(a == b) << 2 | (uint64_t)(a > b) << 3);
        float single = (float)a;
        if (fabsf(single) > 1.2e-38f)
            result(single);
        int32_t whole = (int32_t)any();
        result(whole);
        result((uint32_t)whole);
        if (fabs(a) < 2e9) {
            part((uint32_t)(int32_t)a);
            part((uint32_t)fabs(a));
        }
    }
    return sum;
}
