/* rom_sums.c - MD5 (RFC 1321), SHA-1, SHA-224 and SHA-256 (FIPS 180-4) as the ROM computes them. The contexts are
 * those of ESP-IDF's esp32c3/rom/md5_hash.h and sha.h, and hold what the true ROM leaves in them in Espressif's
 * emulator. The SHA accelerator itself is not modelled for programs: only these functions reach it. The cycles are an
 * estimate. */

static uint32_t turned(uint32_t x, uint32_t by) {
    return x << by | x >> (32 - by);
}

static void rom_takes_in(nh_part *p, chip *c, uint8_t *to, uint32_t from, uint32_t n) {
    for (uint32_t i = 0; i < n; i++)
        to[i] = (uint8_t)rom_load(p, c, from + i);
}
static void rom_gives_out(nh_part *p, chip *c, uint32_t to, const void *from, uint32_t n) {
    for (uint32_t i = 0; i < n; i++)
        bus_write(p, c, to + i, ((const uint8_t *)from)[i], 1);
}

/* ------------------------------------------------------------------ MD5 */

typedef struct md5 {
    uint32_t state[4], bits[2];
    uint8_t in[64];
} md5;

static void md5_block(md5 *m) {
    static const uint8_t by[4][4] = {{7, 12, 17, 22}, {5, 9, 14, 20}, {4, 11, 16, 23}, {6, 10, 15, 21}};
    uint32_t a = m->state[0], b = m->state[1], c = m->state[2], d = m->state[3];
    for (uint32_t i = 0; i < 64; i++) {
        uint32_t round = i / 16, f, n;
        switch (round) {
        case 0:
            f = (b & c) | (~b & d), n = i;
            break;
        case 1:
            f = (d & b) | (~d & c), n = 5 * i + 1;
            break;
        case 2:
            f = b ^ c ^ d, n = 3 * i + 5;
            break;
        default:
            f = c ^ (b | ~d), n = 7 * i;
            break;
        }
        uint32_t constant = (uint32_t)(fabs(nh_sin(i + 1.0)) * 4294967296.0);
        uint32_t next = b + turned(a + f + constant + assemble(m->in + 4 * (n % 16), 4), by[round][i % 4]);
        a = d, d = c, c = b, b = next;
    }
    m->state[0] += a, m->state[1] += b, m->state[2] += c, m->state[3] += d;
}

static void md5_adds(md5 *m, const uint8_t *more, uint32_t n) {
    uint32_t in = m->bits[0] / 8 % 64;
    uint64_t bits = ((uint64_t)m->bits[1] << 32 | m->bits[0]) + 8 * (uint64_t)n;
    m->bits[0] = (uint32_t)bits, m->bits[1] = (uint32_t)(bits >> 32);
    for (uint32_t i = 0; i < n; i++) {
        m->in[in++] = more[i];
        if (in == 64) {
            md5_block(m);
            in = 0;
        }
    }
}

static void rom_md5(nh_part *p, chip *c, uint32_t at, uint64_t *cycles) {
    static const md5 begun = {.state = {0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476}};
    md5 m;
    if (at == 0x40000614) {                    /* MD5Init */
        rom_gives_out(p, c, A(0), &begun, 24); /* what the buffer holds stays */
        return;
    }
    uint32_t context = at == 0x40000618 ? A(0) : A(1);
    rom_takes_in(p, c, (uint8_t *)&m, context, sizeof m);
    if (at == 0x40000618) { /* MD5Update */
        *cycles = 12 * (uint64_t)A(2) + 40;
        for (uint32_t done = 0; done < A(2);) {
            uint8_t piece[64];
            uint32_t n = A(2) - done < sizeof piece ? A(2) - done : sizeof piece;
            rom_takes_in(p, c, piece, A(1) + done, n);
            md5_adds(&m, piece, n);
            done += n;
        }
        rom_gives_out(p, c, context, &m, sizeof m);
        return;
    }
    uint8_t bits[8], end[64] = {0x80}; /* MD5Final */
    uint32_t in = m.bits[0] / 8 % 64;
    memcpy(bits, m.bits, 8);
    md5_adds(&m, end, (in < 56 ? 56 : 120) - in);
    md5_adds(&m, bits, 8);
    rom_gives_out(p, c, A(0), m.state, 16);
    memset(&m, 0, sizeof m);
    rom_gives_out(p, c, context, &m, sizeof m);
    *cycles = 1000;
}

/* ------------------------------------------------------------------ SHA */

typedef struct sha {
    uint8_t started, in_hardware, unused[2];
    uint32_t type; /* 0: SHA-1, 1: SHA-224, 2: SHA-256 */
    uint32_t state[16];
    uint8_t in[128];
    uint32_t bits[4];
} sha;

/* The first 32 bits behind the point of the square or the cube root of the n-th prime, and of the square root of the
 * n-th prime from the ninth on the 32 bits after those: FIPS 180-4, 4.2.2 and 5.3 */
static const uint32_t sha_begins[3][8] = {
    {0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0},
    {0xc1059ed8, 0x367cd507, 0x3070dd17, 0xf70e5939, 0xffc00b31, 0x68581511, 0x64f98fa7, 0xbefa4fa4},
    {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19},
};
static const uint32_t sha_rounds[64] = {
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
};

static void sha1_block(uint32_t *h, const uint32_t *first) {
    uint32_t w[80], a = h[0], b = h[1], c = h[2], d = h[3], e = h[4];
    for (int i = 0; i < 80; i++) {
        w[i] = i < 16 ? first[i] : turned(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1);
        uint32_t f = i < 20   ? ((b & c) | (~b & d)) + 0x5a827999
                     : i < 40 ? (b ^ c ^ d) + 0x6ed9eba1
                     : i < 60 ? ((b & c) | (b & d) | (c & d)) + 0x8f1bbcdc
                              : (b ^ c ^ d) + 0xca62c1d6;
        uint32_t next = turned(a, 5) + f + e + w[i];
        e = d, d = c, c = turned(b, 30), b = a, a = next;
    }
    h[0] += a, h[1] += b, h[2] += c, h[3] += d, h[4] += e;
}

static void sha2_block(uint32_t *h, const uint32_t *first) {
    uint32_t w[64], v[8];
    memcpy(v, h, sizeof v);
    for (int i = 0; i < 64; i++) {
        w[i] = first[i % 16];
        if (i >= 16) {
            uint32_t x = w[i - 15], y = w[i - 2];
            w[i] = w[i - 16] + w[i - 7] + (turned(x, 25) ^ turned(x, 14) ^ x >> 3) +
                   (turned(y, 15) ^ turned(y, 13) ^ y >> 10);
        }
        uint32_t a = v[0], e = v[4];
        uint32_t t =
            v[7] + (turned(e, 26) ^ turned(e, 21) ^ turned(e, 7)) + ((e & v[5]) ^ (~e & v[6])) + sha_rounds[i] + w[i];
        uint32_t u = (turned(a, 30) ^ turned(a, 19) ^ turned(a, 10)) + ((a & v[1]) ^ (a & v[2]) ^ (v[1] & v[2]));
        memmove(v + 1, v, 7 * sizeof v[0]);
        v[4] += t, v[0] = t + u;
    }
    for (int i = 0; i < 8; i++)
        h[i] += v[i];
}

/* The accelerator goes on from what it holds unless another context was in it, or this one is new. */
static void sha_block(chip *c, sha *s) {
    uint32_t h[8], words[16];
    if (s->started && !s->in_hardware)
        memcpy(c->hash, s->state, sizeof c->hash);
    for (int i = 0; i < 8; i++)
        h[i] = s->started ? __builtin_bswap32(c->hash[i]) : sha_begins[s->type][i];
    for (int i = 0; i < 16; i++)
        words[i] = __builtin_bswap32(assemble(s->in + 4 * i, 4));
    s->type ? sha2_block(h, words) : sha1_block(h, words);
    for (int i = 0; i < 8; i++)
        c->hash[i] = __builtin_bswap32(h[i]);
    s->started = s->in_hardware = 1;
}

static void sha_adds(chip *c, sha *s, const uint8_t *more, uint32_t n) {
    uint32_t in = s->bits[0] / 8 % 64;
    uint64_t bits = ((uint64_t)s->bits[1] << 32 | s->bits[0]) + 8 * (uint64_t)n;
    s->bits[0] = (uint32_t)bits, s->bits[1] = (uint32_t)(bits >> 32);
    for (uint32_t i = 0; i < n; i++) {
        s->in[in++] = more[i];
        if (in == 64) {
            sha_block(c, s);
            in = 0;
        }
    }
}

static void rom_sha(nh_part *p, chip *c, uint32_t at, uint64_t *cycles) {
    static const uint32_t words[] = {5, 7, 8};
    sha s = {0};
    if (at == 0x40000650) { /* ets_sha_init */
        s.type = A(1);
        *cycles = 200;
        if (A(1) > 2) {
            A(0) = 0x102;
            return;
        }
        rom_gives_out(p, c, A(0), &s, sizeof s);
        A(0) = 0;
        return;
    }
    rom_takes_in(p, c, (uint8_t *)&s, A(0), sizeof s);
    if (s.type > 2) {
        nh_fault(p, "the ROM is to go on with a sum of the kind %u, which ets_sha_init() has not begun",
                 (unsigned)s.type);
        return;
    }
    if (at == 0x4000065c) { /* ets_sha_update */
        *cycles = 3 * (uint64_t)A(2) + 100;
        for (uint32_t done = 0; done < A(2);) {
            uint8_t piece[64];
            uint32_t n = A(2) - done < sizeof piece ? A(2) - done : sizeof piece;
            rom_takes_in(p, c, piece, A(1) + done, n);
            sha_adds(c, &s, piece, n);
            done += n;
        }
        if (A(3) && s.in_hardware)
            memcpy(s.state, c->hash, 4 * words[s.type]);
        rom_gives_out(p, c, A(0), &s, sizeof s);
        return;
    }
    uint8_t bits[8], end[64] = {0x80}; /* ets_sha_finish */
    uint32_t in = s.bits[0] / 8 % 64;
    for (int i = 0; i < 8; i++)
        bits[i] = (uint8_t)(s.bits[i < 4] >> 8 * (3 - i % 4));
    sha_adds(c, &s, end, (in < 56 ? 56 : 120) - in);
    sha_adds(c, &s, bits, 8);
    memcpy(s.state, c->hash, 4 * words[s.type]);
    rom_gives_out(p, c, A(0), &s, sizeof s);
    rom_gives_out(p, c, A(1), c->hash, 4 * words[s.type]);
    A(0) = 0;
    *cycles = 600;
}

static bool rom_sums(nh_part *p, chip *c, uint32_t at, uint64_t *cycles) {
    if (at >= 0x40000614 && at <= 0x4000061c)
        rom_md5(p, c, at, cycles);
    else if (at == 0x40000650 || at == 0x4000065c || at == 0x40000660)
        rom_sha(p, c, at, cycles);
    else if (at != 0x40000644 && at != 0x40000648) /* ets_sha_enable and ets_sha_disable: its clock */
        return false;
    return true;
}
