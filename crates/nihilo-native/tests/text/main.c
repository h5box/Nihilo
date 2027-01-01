/* hal_text.h against the C library. Exit code 1 and a line for the first difference. */
#include "hal_text.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(what, ...)                                                                                               \
    do {                                                                                                               \
        if (!(what)) {                                                                                                 \
            printf("line %d: %s: ", __LINE__, #what);                                                                  \
            printf(__VA_ARGS__);                                                                                       \
            return 1;                                                                                                  \
        }                                                                                                              \
    } while (0)

static uint32_t state = 1;
static uint32_t any(void) {
    state ^= state << 13;
    state ^= state >> 17;
    return state ^= state << 5;
}

static const int64_t tens[] = {1, 10, 100, 1000, 10000, 100000, 1000000, 10000000, 100000000, 1000000000};

/* `value` with `places` behind the point as printf() writes its two halves */
static void wanted(char *to, size_t room, int64_t value, int places) {
    int64_t size = llabs(value);
    int n = snprintf(to, room, "%s%" PRId64, value < 0 ? "-" : "", size / tens[places]);
    if (places)
        snprintf(to + n, room - (size_t)n, ".%0*" PRId64, places, size % tens[places]);
}

static int numbers(int32_t value, int places) {
    char want[32], have[32];
    hal_text t = HAL_TEXT(have);
    wanted(want, sizeof want, value, places);
    hal_text_add_number(&t, value, places);
    CHECK(!strcmp(have, want) && t.length == strlen(want) && !t.cut, "%s, not %s", have, want);
    int32_t back = 7;
    const char *at = have;
    CHECK(hal_text_number(&at, places, &back) && back == value && !*at, "%s read as %" PRId32, have, back);

    int digits = 1 + (int)(any() % 10);
    snprintf(want, sizeof want, "%0*" PRIu32, digits, (uint32_t)value);
    t = HAL_TEXT(have);
    hal_text_add_digits(&t, (uint32_t)value, digits);
    CHECK(!strcmp(have, want), "%s, not %s", have, want);
    digits = 1 + digits % 8;
    snprintf(want, sizeof want, "%0*" PRIx32, digits, (uint32_t)value);
    t = HAL_TEXT(have);
    hal_text_add_hex(&t, (uint32_t)value, digits);
    CHECK(!strcmp(have, want), "%s, not %s", have, want);
    return 0;
}

/* Whole numbers as strtoll() reads them, where there are any and they fit */
static int reading(const char *text) {
    char *end;
    long long want = strtoll(text, &end, 10);
    bool is_one = end != text && want >= INT32_MIN && want <= INT32_MAX;
    int32_t have = 7;
    const char *at = text;
    CHECK(hal_text_number(&at, 0, &have) == is_one, "'%s'", text);
    CHECK(have == (is_one ? want : 7), "'%s' read as %" PRId32, text, have);
    CHECK(at == (is_one ? end : text), "'%s' ends at '%s'", text, at);
    return 0;
}

static int words(void) {
    static const char *const some[] = {"", "a", "ab", "abc", "abd", "b", "\xc3\xa4", "set ", "set 12"};
    enum { COUNT = sizeof some / sizeof *some };
    for (int i = 0; i < COUNT; i++) {
        CHECK(hal_text_length(some[i]) == strlen(some[i]), "%s", some[i]);
        for (int k = 0; k < COUNT; k++) {
            const char *a = some[i], *b = some[k], *after = hal_text_after(a, b);
            CHECK(hal_text_same(a, b) == !strcmp(a, b), "%s and %s", a, b);
            CHECK(after == (strncmp(a, b, strlen(b)) ? NULL : a + strlen(b)), "%s and %s", a, b);
        }
    }
    /* In every room what snprintf() leaves in it, and nothing behind it. */
    for (size_t room = 0; room < 20; room++) {
        char have[24], want[24];
        memset(have, '#', sizeof have);
        memset(want, '#', sizeof want);
        int whole = snprintf(want, room, "cell %s%c", "3.907", 'V');
        hal_text t = hal_text_in(have, room);
        hal_text_add(&t, "cell ");
        hal_text_add_number(&t, 3907, 3);
        hal_text_add_char(&t, 'V');
        CHECK(!memcmp(have, want, sizeof have), "%zu bytes of room", room);
        CHECK(t.cut == ((size_t)whole >= room) && t.length == (room ? strlen(want) : 0), "%zu bytes of room", room);
    }
    /* A letter of two bytes and one of three: whole or not at all. */
    static const size_t lengths[] = {0, 0, 1, 1, 3, 3, 3, 6, 7, 7};
    for (size_t room = 0; room < sizeof lengths / sizeof *lengths; room++) {
        char have[12] = {0};
        hal_text t = hal_text_in(have, room);
        hal_text_add(&t, "a\xc3\xa4\xe2\x82\xac!");
        hal_text_add(&t, room < 8 ? "x" : "");
        CHECK(t.length == lengths[room] && strlen(have) == lengths[room] && t.cut == (room < 8), "%zu bytes of room",
              room);
    }
    return 0;
}

/* With places behind the point; `value` 7 and `rest` the text itself: there is no number. */
static const struct {
    const char *text;
    int places;
    int32_t value;
    const char *rest;
} fractions[] = {
    {"-12.34", 2, -1234, ""},
    {"-12.340 V", 2, -1234, " V"},
    {" +5", 3, 5000, ""},
    {"1.999", 2, 199, ""},
    {"-0.5", 1, -5, ""},
    {"-0.05", 1, 0, ""},
    {"3.", 1, 30, "."},
    {".5", 1, 5, ""},
    {"1.2.3", 1, 12, ".3"},
    {"2147483.647", 3, INT32_MAX, ""},
    {"-2147483.648", 3, INT32_MIN, ""},
    {"2147483.6479", 3, INT32_MAX, ""},
    {"2147483.648", 3, 7, "2147483.648"},
    {"2147484", 3, 7, "2147484"},
    {"0.00000000000000000001", 9, 0, ""},
    {"0", 9, 0, ""},
    {"3", 9, 7, "3"},
    {"-", 2, 7, "-"},
    {".", 2, 7, "."},
    {"volts", 2, 7, "volts"},
    {"", 2, 7, ""},
};

int main(void) {
    static const int32_t edges[] = {0, 1, -1, 9, 10, 99, 100, -100, 1000000000, INT32_MAX, INT32_MIN, INT32_MIN + 1};
    for (size_t i = 0; i < sizeof edges / sizeof *edges; i++)
        for (int places = 0; places < 10; places++)
            if (numbers(edges[i], places))
                return 1;
    for (int i = 0; i < 300000; i++)
        if (numbers((int32_t)any() >> any() % 32, (int)(any() % 10)))
            return 1;
    for (int i = 0; i < 300000; i++) {
        char text[16];
        size_t n = any() % sizeof text;
        for (size_t k = 0; k < n; k++)
            text[k] = " +-0123456789012345678x"[any() % 23];
        text[n] = 0;
        if (reading(text))
            return 1;
    }
    for (long long i = -3; i <= 3; i++)
        for (int below = 0; below < 2; below++) {
            char text[24];
            snprintf(text, sizeof text, "%lld", (below ? (long long)INT32_MIN : INT32_MAX) + i);
            if (reading(text))
                return 1;
        }
    for (size_t i = 0; i < sizeof fractions / sizeof *fractions; i++) {
        int32_t value = 7;
        const char *at = fractions[i].text;
        bool is_one = hal_text_number(&at, fractions[i].places, &value);
        CHECK(value == fractions[i].value && is_one == (value != 7), "'%s' read as %" PRId32, fractions[i].text, value);
        CHECK(!strcmp(at, fractions[i].rest), "'%s' ends at '%s'", fractions[i].text, at);
    }
    return words();
}
