typedef unsigned u;
typedef int i32;
static long sys(long n, long a, long b, long c) {
    register long a0 asm("a0") = a, a1 asm("a1") = b, a2 asm("a2") = c, a7 asm("a7") = n;
    asm volatile("ecall" : "+r"(a0) : "r"(a1), "r"(a2), "r"(a7) : "memory");
    return a0;
}
#define F(t, a) ((t)(a))
static int bad;
static void put(const char *s, int n) {
    sys(64, 1, (long)s, n);
}
__attribute__((noinline)) static void fails(const char *w) {
    bad++;
    int n = 0;
    while (w[n])
        n++;
    put(w, n);
}
void _start(void) {
    u (*udiv)(u, u) = F(u(*)(u, u), UDIV);
    u (*mul)(u, u) = F(u(*)(u, u), MUL);
    char *(*fix)(char *, i32, int) = F(char *(*)(char *, i32, int), FIXED);
    u x = 1;
    char out[24];
    for (int k = 0; k < 200000; k++) {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        u a = x;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        u b = x >> (k % 32);
        u hw;
        if (b) {
            asm("divu %0,%1,%2" : "=r"(hw) : "r"(a), "r"(b));
            if (udiv(a, b) != hw) {
                fails("div\n");
                break;
            }
        }
        asm("mul %0,%1,%2" : "=r"(hw) : "r"(a), "r"(b));
        if (mul(a, b) != hw) {
            fails("mul\n");
            break;
        }
    }
    static const i32 v[] = {0, 4, 5, 9, -4, -5, -1, 2345, 2304, -1234, 10049, 10050, -4000, 12500, 99, 95, -95, -99};
    for (unsigned k = 0; k < sizeof v / sizeof *v; k++)
        for (int d = 1; d < 3; d++) {
            char *e = fix(out, v[k], d);
            *e++ = ' ';
            put(out, e - out);
        }
    put("\n", 1);
    if (!bad)
        put("arith same\n", 11);
    sys(93, bad, 0, 0);
}
