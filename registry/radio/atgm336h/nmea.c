#include "nmea.h"

static int hex(char c) {
    return c >= '0' && c <= '9' ? c - '0' : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1;
}

/* Text behind the comma number `index`, up to the next comma or the end. */
static const char *field(const nmea *n, int index) {
    const char *s = n->text;
    for (; index; s++) {
        if (!*s)
            return s;
        index -= *s == ',';
    }
    return s;
}

/* A number with so many digits behind the point; what comes behind these is cut off. */
static bool fixed(const char *s, int digits, int32_t *out) {
    bool minus = *s == '-', any = false;
    int behind = -1;
    int64_t v = 0;
    for (s += minus; *s && *s != ','; s++) {
        if (*s == '.' && behind < 0) {
            behind = 0;
            continue;
        }
        if (*s < '0' || *s > '9')
            return false;
        any = true;
        if (behind >= digits)
            continue;
        v = v * 10 + (*s - '0');
        behind += behind >= 0;
        if (v > INT32_MAX)
            return false;
    }
    for (int i = behind < 0 ? 0 : behind; i < digits; i++)
        v *= 10;
    if (!any || v > INT32_MAX)
        return false;
    *out = (int32_t)(minus ? -v : v);
    return true;
}

/* ddmm.mmmmm with `digits` places for the degrees, and N, S, E or W behind the comma. */
static bool angle(const char *s, int digits, char minus, int32_t most, int32_t *e7) {
    int32_t degrees = 0, minutes;
    for (int i = 0; i < digits; i++, s++) {
        if (*s < '0' || *s > '9')
            return false;
        degrees = degrees * 10 + (*s - '0');
    }
    if (!fixed(s, 6, &minutes) || minutes < 0 || minutes >= 60000000)
        return false;
    while (*s && *s != ',')
        s++;
    if (!*s)
        return false;
    if (degrees * 60 + minutes / 1000000 > most * 60)
        return false;
    int32_t v = degrees * 10000000 + (minutes + 3) / 6;
    *e7 = s[1] == minus ? -v : v;
    return true;
}

static int two(const char *s) {
    return s[0] >= '0' && s[0] <= '9' && s[1] >= '0' && s[1] <= '9' ? (s[0] - '0') * 10 + s[1] - '0' : -1;
}

static bool time_of_day(const char *s, nmea_place *p) {
    int h = two(s), m = h < 0 ? -1 : two(s + 2), sec = m < 0 ? -1 : two(s + 4);
    if (sec < 0 || h > 23 || m > 59 || sec > 60)
        return false;
    p->hour = (uint8_t)h;
    p->minute = (uint8_t)m;
    p->second = (uint8_t)sec;
    return true;
}

static bool where(const nmea *n, int index, nmea_place *p) {
    return angle(field(n, index), 2, 'S', 90, &p->latitude_e7) &&
           angle(field(n, index + 2), 3, 'W', 180, &p->longitude_e7);
}

static bool rmc(nmea *n) {
    nmea_place p = n->place;
    int32_t v;
    const char *date = field(n, 9);
    p.fix = *field(n, 2) == 'A';
    if (p.fix && !where(n, 3, &p))
        return false;
    time_of_day(field(n, 1), &p);
    if (p.fix && fixed(field(n, 7), 3, &v) && v >= 0) /* knots: 1852 m an hour */
        p.speed_mm_s = (uint32_t)((uint64_t)(uint32_t)v * 1852 / 3600);
    if (p.fix && fixed(field(n, 8), 2, &v) && v >= 0 && v < 36000)
        p.course_centideg = (uint16_t)v;
    int day = two(date), month = day < 0 ? -1 : two(date + 2), year = month < 0 ? -1 : two(date + 4);
    if (year >= 0 && day >= 1 && day <= 31 && month >= 1 && month <= 12) {
        p.day = (uint8_t)day;
        p.month = (uint8_t)month;
        p.year = (uint16_t)(2000 + year);
    }
    n->place = p;
    return true;
}

static bool gga(nmea *n) {
    nmea_place p = n->place;
    int32_t v;
    p.fix = *field(n, 6) >= '1' && *field(n, 6) <= '8';
    if (p.fix && !where(n, 2, &p))
        return false;
    time_of_day(field(n, 1), &p);
    if (fixed(field(n, 7), 0, &v) && v >= 0 && v < 256)
        p.satellites = (uint8_t)v;
    if (p.fix && fixed(field(n, 9), 2, &v))
        p.altitude_cm = v;
    n->place = p;
    return true;
}

/* `text` holds `$..*hh`. */
static bool sentence(nmea *n) {
    unsigned sum = 0;
    int star = n->length - 3;
    if (star < 6 || n->text[star] != '*' || hex(n->text[star + 1]) < 0 || hex(n->text[star + 2]) < 0) {
        n->bad++;
        return false;
    }
    for (int i = 1; i < star; i++)
        sum ^= (uint8_t)n->text[i];
    if (sum != (unsigned)(hex(n->text[star + 1]) << 4 | hex(n->text[star + 2]))) {
        n->bad++;
        return false;
    }
    n->good++;
    n->text[star] = 0;
    /* $ttsss: two letters for the system, three for the sentence. */
    const char *kind = n->text + 3;
    if (kind[0] == 'R' && kind[1] == 'M' && kind[2] == 'C')
        return rmc(n);
    if (kind[0] == 'G' && kind[1] == 'G' && kind[2] == 'A')
        return gga(n);
    return false;
}

bool nmea_take(nmea *n, char byte) {
    if (byte == '$') {
        n->length = 0;
    } else if (!n->length) {
        return false;
    } else if (byte == '\r' || byte == '\n') {
        bool fresh = sentence(n);
        n->length = 0;
        return fresh;
    } else if (n->length >= sizeof n->text - 1) {
        n->bad++;
        n->length = 0;
        return false;
    }
    n->text[n->length++] = byte;
    return false;
}
