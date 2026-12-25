/* Calls functions of the ROM and says with the ROM's own ets_printf() what they gave, on the serial port UART0 and on
 * USB, again and again. The true ROM, in Espressif's emulator or in a chip, has to say the same as the model, but for
 * the cycles. The numbers are the functions' addresses, registry/mcu/esp32c3/soc/rom_names.h has their names.
 *
 * With PRINTS, STRINGS or SUMS defined it says that part alone. */
#include "board.h"
#include "hal.h"
#include "hal_timer.h"

#define ROM(at, type, ...) ((type(*)(__VA_ARGS__))(at))
#define print ROM(0x40000040, int, const char *, ...)
#define delay_us ROM(0x40000050, void, uint32_t)
#define send ROM(0x40000068, int, uint8_t)
#define idle ROM(0x40000084, void, int)

static uint32_t sum;
static void add(uint32_t v) {
    sum = (sum << 5 | sum >> 27) ^ v;
}
static void two(uint64_t v) {
    print("%08x%08x ", (uint32_t)(v >> 32), (uint32_t)v);
}

static const char mixed[] = "\t\n \x1f\x7f\x80\xff!/09:@AFGZ[`afgz{~";
static const uint32_t singles[] = {0,          0x80000000, 0x3f800000, 0xbfc00000, 0x00000001, 0x007fffff, 0x00800000,
                                   0x7f7fffff, 0x7f800000, 0xff800000, 0x7fc00000, 0xffc12345, 0x4f000000, 0xcf000000,
                                   0x5f000000, 0x40490fdb, 0xc2f6e979, 0x4effffff, 0x33800000, 0x3f000001};
static const uint64_t doubles[] = {0,
                                   0x8000000000000000,
                                   0x3ff0000000000000,
                                   0xbff8000000000000,
                                   1,
                                   0x000fffffffffffff,
                                   0x7fefffffffffffff,
                                   0x7ff0000000000000,
                                   0xfff0000000000000,
                                   0x7ff8000000000000,
                                   0xfff8123456789abc,
                                   0x41e0000000000000,
                                   0xc1e0000000200000,
                                   0x43e0000000000000,
                                   0x400921fb54442d18,
                                   0xc05edd3c07ee0b0b,
                                   0x3690000000000000,
                                   0x380fffffffffffff,
                                   0x3ff0000010000000,
                                   0x47efffffefffffff};
static const uint64_t wholes[] = {0,
                                  1,
                                  ~0ull,
                                  7,
                                  0x80000000,
                                  0xffffffff80000000,
                                  0x100000000,
                                  0x7fffffff,
                                  1234567890123456789,
                                  0x8000000000000000,
                                  0xfffffffffffffff9,
                                  0x1000000010000001};
#define COUNT(a) (int)(sizeof(a) / sizeof(a)[0])

static __attribute__((unused)) void prints(void) {
    int n;
#define P(...)                                                                                                         \
    n = print(__VA_ARGS__);                                                                                            \
    print("<%d>\n", n)
    P("plain\n");
    P("cr\r\nx a\rb");
    P("%d %d %d", 1, -5, 2147483647);
    P("%u %x %X", 4000000000u, 0xabcdefu, 0xabcdefu);
    P("%p %c %s %%", (void *)0x3fc80000, 'q', "text");
    P("%% %% %d %%", 7);
    P("[%5d][%-5d][%05d]", 42, 42, 42);
    P("[%8x][%08X][%-08x]", 0xabcu, 0xabcu, 0xabcu);
    P("[%10s][%-10s][%.3s]", "abcdef", "abcdef", "abcdef");
    P("%ld %lu %lx", 7L, 8UL, 9UL);
    P("%lld %llu %llx", -5000000000LL, 5ULL, 5000000000ULL);
    P("[%s]%c", (char *)0, 0x41);
    P("[%.5d][%.0d][%05d][%5d][%-5d]", 5, 0, -42, -42, -42);
    P("[%2d][%02x][%5c]", 12345, 0xabcdu, 'a');
    P("[%20lld][%020llx][%-20lld]", 5LL, 5ULL, 5LL);
    P("%d %lld %d %lld %s", 1, 2LL, 3, 4LL, "end");
    P("%D %U %C", -6, 7u, 'z');
    P("%hd %hhd %hx", 1, 2, 3);
    P("%i %5o %f", 1, 2, 3);
    P("");
    for (const char *s = "sent\r\n"; *s; s++)
        print("%d", send((uint8_t)*s));
    static const uint16_t where[] = {0x100, 0, 1, 0x101}; /* the serial port, nowhere, USB, both */
    for (int i = 0; i < COUNT(where); i++) {
        *(volatile uint16_t *)0x3fcdffd0 = where[i];
        send((uint8_t)('A' + i));
        ROM(0x4000006c, int, uint8_t)((uint8_t)('a' + i)); /* uart_tx_one_char2 */
        print("%d", i);
    }
    print("\n");
    ROM(0x40000044, void, void *)(0);
    P("nobody hears this\n");
    ROM(0x40000048, void, void)();
    print("again\n");
}

static uint32_t text[24], other[24]; /* aligned, and with room */
static void fresh(void) {
    for (int i = 0; i < 24; i++)
        text[i] = 0x64636261 + 0x04040404u * (uint32_t)(i % 6), other[i] = 0;
    ((char *)text)[90] = 0;
}
static void shows(const char *name, uint32_t got) {
    sum = 0;
    for (int i = 0; i < 24; i++)
        add(text[i]), add(other[i]);
    print("%s %x %08x\n", name, got, sum);
}

static __attribute__((unused)) void strings(void) {
    char *t = (char *)text, *o = (char *)other;
#define OF(p) ((p) ? (uint32_t)((p) - t) : ~0u)
#define S(name, value)                                                                                                 \
    fresh();                                                                                                           \
    shows(name, (uint32_t)(value))
    S("memset", ROM(0x40000354, char *, void *, int, size_t)(t + 3, 0x177, 21) - t);
    S("memcpy", ROM(0x40000358, char *, void *, const void *, size_t)(o + 1, t + 2, 33) - o);
    S("memmove", ROM(0x4000035c, char *, void *, const void *, size_t)(t + 5, t + 2, 33) - t);
    S("memmove", ROM(0x4000035c, char *, void *, const void *, size_t)(t + 4, t + 8, 32) - t);
    S("memcmp", ROM(0x40000360, int, const void *, const void *, size_t)("abcd1", "abcx1", 5));
    S("memcmp", ROM(0x40000360, int, const void *, const void *, size_t)("abcdefgz", "abcdefga", 8));
    S("strcpy", ROM(0x40000364, char *, char *, const char *)(o + 1, t + 60) - o);
    S("strncpy", ROM(0x40000368, char *, char *, const char *, size_t)(t + 1, "xyz", 11) - t);
    S("strncpy", ROM(0x40000368, char *, char *, const char *, size_t)(t + 1, "xyzuv", 3) - t);
    S("strcmp", ROM(0x4000036c, int, const char *, const char *)("same", "same"));
    S("strncmp", ROM(0x40000370, int, const char *, const char *, size_t)("abz", "aba", 3));
    S("strncmp", ROM(0x40000370, int, const char *, const char *, size_t)("abz", "aba", 2));
    S("strlen", ROM(0x40000374, size_t, const char *)(t + 7));
    S("strstr", OF(ROM(0x40000378, char *, const char *, const char *)(t, "wxa")));
    S("strstr", OF(ROM(0x40000378, char *, const char *, const char *)(t, "wxy")));
    S("strstr", OF(ROM(0x40000378, char *, const char *, const char *)(t + 3, "")));
    S("bzero", (ROM(0x4000037c, void, void *, size_t)(t + 6, 9), 0));
    S("memccpy", ROM(0x400003c4, char *, void *, const void *, int, size_t)(o, t, 'g', 20) - o);
    S("memchr", OF(ROM(0x400003c8, char *, const void *, int, size_t)(t, 'e', 20)));
    S("memchr", OF(ROM(0x400003c8, char *, const void *, int, size_t)(t, 'e', 4)));
    S("memrchr", OF(ROM(0x400003cc, char *, const void *, int, size_t)(t, 'e', 60)));
    S("strcasecmp", ROM(0x400003d0, int, const char *, const char *)("aBz", "AbC"));
    S("strcasestr", OF(ROM(0x400003d4, char *, const char *, const char *)(t, "WXA")));
    S("strcat", ROM(0x400003d8, char *, char *, const char *)(t + 80, "XY") - t);
    S("strchr", OF(ROM(0x400003e0, char *, const char *, int)(t + 6, 'c')));
    S("strchr", OF(ROM(0x400003e0, char *, const char *, int)(t, 'z')));
    S("strcspn", ROM(0x400003e4, size_t, const char *, const char *)(t, "zkj"));
    S("strcoll", ROM(0x400003e8, int, const char *, const char *)("b", "e") < 0);
    S("strlcat", ROM(0x400003ec, size_t, char *, const char *, size_t)(t + 80, "XYZUV", 14));
    S("strlcpy", ROM(0x400003f0, size_t, char *, const char *, size_t)(o, t, 14));
    S("strlwr", ROM(0x400003f4, char *, char *)(ROM(0x40000418, char *, char *)(t + 50)) - t);
    S("strupr", ROM(0x40000418, char *, char *)(t + 50) - t);
    S("strncasecmp", ROM(0x400003f8, int, const char *, const char *, size_t)("aBz", "AbC", 3));
    S("strncat", ROM(0x400003fc, char *, char *, const char *, size_t)(t + 80, "XYZ", 2) - t);
    S("strnlen", ROM(0x40000404, size_t, const char *, size_t)(t, 14));
    S("strnlen", ROM(0x40000404, size_t, const char *, size_t)(t + 80, 14));
    S("strrchr", OF(ROM(0x40000408, char *, const char *, int)(t, 'c')));
    S("strspn", ROM(0x40000410, size_t, const char *, const char *)(t, "dcba"));
    char *walks = t + 60;
    S("strsep", ROM(0x4000040c, char *, char **, const char *)(&walks, "ih") - t);
    print("%d\n", (int)(walks - t));
    S("abs", ROM(0x40000424, int, int)(-5));
    S("utoa", ROM(0x40000444, char *, unsigned, char *, int)(4000000000u, o, 7) - o);
    S("itoa", ROM(0x40000448, char *, int, char *, int)(-123, o, 10) - o);
    S("itoa", ROM(0x40000448, char *, int, char *, int)(-123, o, 16) - o);
    two(ROM(0x40000428, uint64_t, int, int)(-17, 5));
    two(ROM(0x40000430, uint64_t, int, int)(17, -5));
    for (uint32_t at = 0x40000388; at <= 0x400003c0; at += 4) {
        sum = 0;
        for (int i = 0; i < (int)sizeof mixed; i++)
            add(ROM(at, uint32_t, int)((uint8_t)mixed[i]));
        print("%x ", sum);
    }
    print("\ncrc");
    fresh();
    for (uint32_t at = 0x40000628; at <= 0x4000063c; at += 4)
        print(" %x", ROM(at, uint32_t, uint32_t, const void *, uint32_t)(at >> 2 & 3, t, 41));
    print("\n");
}

static __attribute__((unused)) void sums(void) {
    static const uint32_t pair_singles[] = {0x40000770, 0x400007bc, 0x40000854, 0x40000898, 0x400007c8, 0x4000081c,
                                            0x40000824, 0x4000082c, 0x40000838, 0x4000087c, 0x400008c8};
    static const uint32_t pair_doubles[] = {0x4000076c, 0x400007b0, 0x40000848, 0x40000894};
    static const uint32_t judge_doubles[] = {0x400007c4, 0x40000818, 0x40000820, 0x40000828,
                                             0x40000834, 0x40000864, 0x400008c4};
    static const uint32_t pair_wholes[] = {0x400007b4, 0x4000083c, 0x4000084c, 0x400008ac, 0x400008bc};
    static const uint32_t shifts[] = {0x4000077c, 0x40000780, 0x40000830};
    static const uint32_t one_whole[] = {0x40000784, 0x4000086c, 0x40000790, 0x40000798,
                                         0x400007a4, 0x400007d0, 0x40000884};
    static const uint32_t one_word[] = {0x40000788, 0x40000794, 0x4000079c, 0x400007a8,
                                        0x400007d4, 0x40000880, 0x40000888};
    static const uint32_t words[] = {0x400007c0, 0x40000840, 0x40000858, 0x400008b4, 0x400008c0};
    typedef uint32_t u32;
    typedef uint64_t u64;
    for (int f = 0; f < COUNT(pair_singles); f++) {
        sum = 0;
        for (int a = 0; a < COUNT(singles); a++)
            for (int b = 0; b < COUNT(singles); b++)
                add(ROM(pair_singles[f], u32, u32, u32)(singles[a], singles[b]));
        print("%x %08x\n", pair_singles[f], sum);
    }
    for (int f = 0; f < COUNT(pair_doubles); f++) {
        sum = 0;
        for (int a = 0; a < COUNT(doubles); a++)
            for (int b = 0; b < COUNT(doubles); b++) {
                u64 v = ROM(pair_doubles[f], u64, u64, u64)(doubles[a], doubles[b]);
                add((u32)v), add((u32)(v >> 32));
            }
        print("%x %08x\n", pair_doubles[f], sum);
    }
    for (int f = 0; f < COUNT(judge_doubles); f++) {
        sum = 0;
        for (int a = 0; a < COUNT(doubles); a++)
            for (int b = 0; b < COUNT(doubles); b++)
                add(ROM(judge_doubles[f], u32, u64, u64)(doubles[a], doubles[b]));
        print("%x %08x\n", judge_doubles[f], sum);
    }
    print("singles, doubles, integers\n");
    for (int a = 0; a < COUNT(singles); a++) {
        sum = 0;
        u32 v = singles[a];
        two(ROM(0x400007cc, u64, u32)(v));
        two(ROM(0x400007e0, u64, u32)(v));
        two(ROM(0x400007ec, u64, u32)(v));
        print("%x %x %x\n", ROM(0x400007e4, u32, u32)(v), ROM(0x400007f0, u32, u32)(v), ROM(0x40000870, u32, u32)(v));
    }
    for (int a = 0; a < COUNT(doubles); a++) {
        u64 v = doubles[a];
        two(ROM(0x400007d8, u64, u64)(v));
        two(ROM(0x40000868, u64, u64)(v));
        print("%x %x %x\n", ROM(0x400007dc, u32, u64)(v), ROM(0x400007e8, u32, u64)(v), ROM(0x400008a4, u32, u64)(v));
    }
    for (int a = 0; a < COUNT(wholes); a++) {
        u64 v = wholes[a];
        two(ROM(0x400007f4, u64, u64)(v));
        two(ROM(0x40000804, u64, u64)(v));
        print("%x %x ", ROM(0x400007f8, u32, u64)(v), ROM(0x40000808, u32, u64)(v));
        two(ROM(0x400007fc, u64, u32)((u32)v));
        two(ROM(0x4000080c, u64, u32)((u32)v));
        print("%x %x\n", ROM(0x40000800, u32, u32)((u32)v), ROM(0x40000810, u32, u32)((u32)v));
        for (int f = 0; f < COUNT(one_whole); f++)
            if (v || f < 2 || f > 4) {
                u64 w = ROM(one_whole[f], u64, u64)(v);
                print("%x ", f < 2 ? (u32)(w >> 32) : 0), print("%x ", (u32)w);
            }
        for (int f = 0; f < COUNT(one_word); f++)
            if ((u32)v || f < 1 || f > 3)
                print("%x ", ROM(one_word[f], u32, u32)((u32)v));
        print("\n");
    }
    for (int f = 0; f < COUNT(pair_wholes); f++) {
        sum = 0;
        for (int a = 0; a < COUNT(wholes); a++)
            for (int b = 1; b < COUNT(wholes); b++) {
                u64 v = ROM(pair_wholes[f], u64, u64, u64)(wholes[a], wholes[b]);
                add((u32)v), add((u32)(v >> 32));
            }
        print("%x %08x\n", pair_wholes[f], sum);
    }
    for (int f = 0; f < COUNT(words); f++) {
        sum = 0;
        for (int a = 0; a < COUNT(wholes); a++)
            for (int b = 0; b < COUNT(wholes); b++)
                add(ROM(words[f], u32, u32, u32)((u32)wholes[a], (u32)wholes[b]));
        print("%x %08x\n", words[f], sum);
    }
    for (int f = 0; f < COUNT(shifts); f++) {
        sum = 0;
        for (int n = 0; n < 64; n++) {
            u64 v = ROM(shifts[f], u64, u64, int)(wholes[8 + n % 3], n);
            add((u32)v), add((u32)(v >> 32));
        }
        print("%x %08x\n", shifts[f], sum);
    }
    u64 rest = 0;
    two(ROM(0x400008b0, u64, u64, u64, u64 *)(wholes[8], 1000000007, &rest));
    two(rest);
    print("%d %d ", ROM(0x400007a0, int, u64, u64)(wholes[2], 1), ROM(0x400008a8, int, u64, u64)(wholes[2], 1));
    two(ROM(0x4000088c, u64, u64, int)(doubles[14], 5));
    two(ROM(0x4000088c, u64, u64, int)(doubles[14], -4));
    print("%x %x\n", ROM(0x40000890, u32, u32, int)(singles[15], 9), ROM(0x40000890, u32, u32, int)(singles[15], -2));
}

static uint32_t jump[16];
static volatile int came;
static __attribute__((naked, noinline, returns_twice, unused)) int marks(uint32_t *at) {
    __asm__("li t0, 0x40000420\n jr t0");
}
static __attribute__((noinline, unused)) void leaps(void) {
    ROM(0x4000041c, void, uint32_t *, int)(jump, came == 1 ? 0 : 7);
}

/* The least of some calls, with the call and the reading of the counter, which `nothing` shows alone */
static __attribute__((unused)) void times(void) {
    static uint32_t from[260], to[260];
    static __attribute__((unused)) volatile uint32_t sink;
#define CYCLES(name, call)                                                                                             \
    do {                                                                                                               \
        uint32_t least = ~0u;                                                                                          \
        for (int i = 0; i < 5; i++) {                                                                                  \
            uint32_t before = hal_cycles();                                                                            \
            call;                                                                                                      \
            uint32_t took = hal_cycles() - before;                                                                     \
            least = took < least ? took : least;                                                                       \
        }                                                                                                              \
        print("cycles-" name " %d\n", least);                                                                          \
    } while (0)
    CYCLES("nothing", (void)0);
    CYCLES("abs", sink = ROM(0x40000424, uint32_t, int)(-5));
    CYCLES("memset-16", ROM(0x40000354, void, void *, int, size_t)(to, 1, 16));
    CYCLES("memset-1024", ROM(0x40000354, void, void *, int, size_t)(to, 1, 1024));
    CYCLES("memcpy-16", ROM(0x40000358, void, void *, const void *, size_t)(to, from, 16));
    CYCLES("memcpy-1024", ROM(0x40000358, void, void *, const void *, size_t)(to, from, 1024));
    CYCLES("memcpy-1024-odd", ROM(0x40000358, void, void *, const void *, size_t)(to, (char *)from + 1, 1024));
    CYCLES("memmove-1024", ROM(0x4000035c, void, void *, const void *, size_t)(to, from, 1024));
    CYCLES("memcmp-1024", sink = ROM(0x40000360, uint32_t, const void *, const void *, size_t)(from, from + 1, 1024));
    fresh();
    CYCLES("strlen-90", sink = ROM(0x40000374, uint32_t, const void *)(text));
    CYCLES("strcmp-90", sink = ROM(0x4000036c, uint32_t, const void *, const void *)(text, text));
    CYCLES("strcpy-90", ROM(0x40000364, void, void *, const void *)(other, text));
    CYCLES("add-single", sink = ROM(0x40000770, uint32_t, uint32_t, uint32_t)(0x40490fdb, 0x3fc00000));
    CYCLES("multiply-single", sink = ROM(0x40000854, uint32_t, uint32_t, uint32_t)(0x40490fdb, 0x3fc00000));
    CYCLES("divide-single", sink = ROM(0x400007bc, uint32_t, uint32_t, uint32_t)(0x40490fdb, 0x3fc00001));
    CYCLES("add-double", sink = (uint32_t)ROM(0x4000076c, uint64_t, uint64_t, uint64_t)(doubles[14], doubles[15]));
    CYCLES("multiply-double", sink = (uint32_t)ROM(0x40000848, uint64_t, uint64_t, uint64_t)(doubles[14], doubles[15]));
    CYCLES("divide-double", sink = (uint32_t)ROM(0x400007b0, uint64_t, uint64_t, uint64_t)(doubles[14], doubles[15]));
    CYCLES("compare-single", sink = ROM(0x40000838, uint32_t, uint32_t, uint32_t)(0x40490fdb, 0x3fc00000));
    CYCLES("to-integer", sink = ROM(0x400007e4, uint32_t, uint32_t)(0x40490fdb));
    CYCLES("from-integer", sink = ROM(0x40000800, uint32_t, uint32_t)(12345));
    CYCLES("divide-64", sink = (uint32_t)ROM(0x400008ac, uint64_t, uint64_t, uint64_t)(wholes[8], 1000000007));
    CYCLES("divide-32", sink = ROM(0x400008b4, uint32_t, uint32_t, uint32_t)(4000000000u, 7));
    CYCLES("crc32-90", sink = ROM(0x40000628, uint32_t, uint32_t, const void *, uint32_t)(0, text, 90));
    CYCLES("delay-1-us", delay_us(1));
    CYCLES("delay-100-us", delay_us(100));
}

static uint32_t putc_before, ticks_before;

/* The stack of hal.h begins where the ROM has its variables. So this goes on below them, and sets them anew. */
static __attribute__((noinline, used)) void work(void) {
    *(volatile uint16_t *)0x3fcdffd0 = 0x101; /* g_usb_print, g_uart_print */
    ROM(0x40000048, void, void)();            /* ets_install_uart_printf */
    ROM(0x4000004c, void, void *)(0);         /* ets_install_putc2 */
    ROM(0x40000588, void, uint32_t)(80);      /* ets_update_cpu_frequency */
    for (;;) {
        print("begin\nreset %d, APB %d, core %d, crystal %d\n", ROM(0x40000018, int, int)(0),
              ROM(0x40000580, int, void)(), ROM(0x40000584, int, void)(), ROM(0x40000598, int, void)());
#if !defined PRINTS && !defined STRINGS && !defined SUMS
#define PRINTS
#define STRINGS
#define SUMS
        print("variables 0x%x %d\n", putc_before, ticks_before);
        times();
#endif
#ifdef PRINTS
        prints();
        came = 0;
        int got = marks(jump);
        came++;
        print("setjmp %d\n", got);
        if (came < 3)
            leaps();
#endif
#ifdef STRINGS
        strings();
#endif
#ifdef SUMS
        sums();
#endif
        print("done\n");
        idle(0);
        hal_sleep_ms(3000);
    }
}

int main(void) {
    putc_before = *(volatile uint32_t *)0x3fcdf638;
    ticks_before = *(volatile uint32_t *)0x3fcdf64c;
    __asm__("li t0, 0x2000\n sub sp, sp, t0\n call work");
    for (;;)
        ;
}
