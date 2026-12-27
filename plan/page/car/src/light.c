/* The light on the car and the shadow under it, worked out once and for all: rays from each corner of each body, from
 * each half millimetre of the board and from the table around it to the window, for a window all around the car, and to
 * the room.
 *
 *   light cull  TRIANGLES SEEN             a byte for each triangle: can it be seen from outside at all?
 *   light bake  TRIANGLES CORNERS LIGHT    everything else; what it writes stands at the end of main()
 *
 * The car stands as src/car.mjs says: x forward, y left, z up from the table, millimetres. No chance in it: the same
 * bytes each time. */
#include <math.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum {
    TURNS = 16,
    FLOOR_TURNS = 32,
    WINDOW = 96,
    SKY = 220,
    BOARD_X = 200,
    BOARD_Y = 240,
    FLOOR = 192,
    AROUND = 48,
    ROWS = 5,
    THREADS = 3
};
#define FLOOR_HALF 190.0f
#define LIFT 45.0f
/* The window as the car sees it: 42.7 degrees high, half its width and half its height as tangents. The same stands in
 * car-stage.js. */
#define KEY_UP 0.678f
#define KEY_WIDE 0.30f
#define KEY_TALL 0.36f

typedef struct {
    float x, y, z;
} vec;
static vec v(float x, float y, float z) {
    return (vec){x, y, z};
}
static vec add(vec a, vec b, float s) {
    return v(a.x + b.x * s, a.y + b.y * s, a.z + b.z * s);
}
static float dot(vec a, vec b) {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}
static vec cross(vec a, vec b) {
    return v(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);
}
static vec unit(vec a) {
    float l = sqrtf(dot(a, a));
    return l > 0 ? v(a.x / l, a.y / l, a.z / l) : a;
}

typedef struct {
    vec a, e1, e2;
    int group;
} triangle;
typedef struct {
    float lo[3], hi[3];
    int first, count;
} box; /* count 0: the two boxes at first and first + 1 */
static triangle *tris;
static box *boxes;
static int n_tris, n_boxes;

static float *centres;
static int *order;
static void around(box *b, int from, int to, const float *raw) {
    for (int k = 0; k < 3; k++)
        b->lo[k] = 1e9f, b->hi[k] = -1e9f;
    for (int i = from; i < to; i++)
        for (int c = 0; c < 3; c++)
            for (int k = 0; k < 3; k++) {
                float p = raw[10 * order[i] + 3 * c + k];
                b->lo[k] = fminf(b->lo[k], p);
                b->hi[k] = fmaxf(b->hi[k], p);
            }
}
static float surface(const float *lo, const float *hi) {
    float x = hi[0] - lo[0], y = hi[1] - lo[1], z = hi[2] - lo[2];
    return x < 0 ? 0 : x * y + y * z + z * x;
}
static void split(int at, int from, int to, const float *raw) {
    box *b = &boxes[at];
    around(b, from, to, raw);
    b->first = from;
    b->count = to - from;
    if (to - from <= 4)
        return;
    enum { BINS = 16 };
    float best = 1e30f, cut = 0;
    int axis = -1;
    for (int k = 0; k < 3; k++) {
        float lo = 1e9f, hi = -1e9f;
        for (int i = from; i < to; i++) {
            float c = centres[3 * order[i] + k];
            lo = fminf(lo, c);
            hi = fmaxf(hi, c);
        }
        if (hi - lo < 1e-4f)
            continue;
        struct heap {
            float lo[3], hi[3];
            int n;
        } bin[BINS], left[BINS];
        for (int i = 0; i < BINS; i++) {
            bin[i].n = 0;
            for (int j = 0; j < 3; j++)
                bin[i].lo[j] = 1e9f, bin[i].hi[j] = -1e9f;
        }
        for (int i = from; i < to; i++) {
            int t = order[i], q = (int)((centres[3 * t + k] - lo) / (hi - lo) * BINS * 0.9999f);
            bin[q].n++;
            for (int c = 0; c < 3; c++)
                for (int j = 0; j < 3; j++) {
                    float p = raw[10 * t + 3 * c + j];
                    bin[q].lo[j] = fminf(bin[q].lo[j], p);
                    bin[q].hi[j] = fmaxf(bin[q].hi[j], p);
                }
        }
        left[0] = bin[0];
        for (int i = 1; i < BINS; i++) {
            left[i] = left[i - 1];
            left[i].n += bin[i].n;
            for (int j = 0; j < 3; j++)
                left[i].lo[j] = fminf(left[i].lo[j], bin[i].lo[j]), left[i].hi[j] = fmaxf(left[i].hi[j], bin[i].hi[j]);
        }
        float rlo[3] = {1e9f, 1e9f, 1e9f}, rhi[3] = {-1e9f, -1e9f, -1e9f};
        int rn = 0;
        for (int i = BINS - 1; i > 0; i--) {
            rn += bin[i].n;
            for (int j = 0; j < 3; j++)
                rlo[j] = fminf(rlo[j], bin[i].lo[j]), rhi[j] = fmaxf(rhi[j], bin[i].hi[j]);
            float cost = surface(rlo, rhi) * rn + surface(left[i - 1].lo, left[i - 1].hi) * left[i - 1].n;
            if (rn && left[i - 1].n && cost < best)
                best = cost, axis = k, cut = lo + (hi - lo) * i / BINS / 0.9999f;
        }
    }
    int mid = from;
    if (axis >= 0)
        for (int i = from; i < to; i++)
            if (centres[3 * order[i] + axis] < cut) {
                int t = order[i];
                order[i] = order[mid];
                order[mid++] = t;
            }
    if (mid == from || mid == to)
        mid = (from + to) / 2;
    int two = n_boxes;
    n_boxes += 2;
    boxes[at].first = two;
    boxes[at].count = 0;
    split(two, from, mid, raw);
    split(two + 1, mid, to, raw);
}

/** Whether anything lies on the way from p into direction d. `but`: a group that does not count; `only`: the one that
 * does. */
static int blocked(vec p, vec d, int but, int only) {
    int stack[64], top = 0;
    const float o[3] = {p.x, p.y, p.z},
                inv[3] = {1 / (fabsf(d.x) < 1e-9f ? 1e-9f : d.x), 1 / (fabsf(d.y) < 1e-9f ? 1e-9f : d.y),
                          1 / (fabsf(d.z) < 1e-9f ? 1e-9f : d.z)};
    stack[top++] = 0;
    while (top) {
        const box *b = &boxes[stack[--top]];
        float near = 0, far = 1e9f;
        for (int k = 0; k < 3; k++) {
            float a = (b->lo[k] - o[k]) * inv[k], c = (b->hi[k] - o[k]) * inv[k];
            near = fmaxf(near, fminf(a, c));
            far = fminf(far, fmaxf(a, c));
        }
        if (near > far)
            continue;
        if (!b->count) {
            stack[top++] = b->first;
            stack[top++] = b->first + 1;
            continue;
        }
        for (int i = b->first; i < b->first + b->count; i++) {
            const triangle *t = &tris[i];
            if (t->group == but || (only >= 0 && t->group != only))
                continue;
            vec h = cross(d, t->e2);
            float a = dot(t->e1, h);
            if (fabsf(a) < 1e-9f)
                continue;
            float f = 1 / a;
            vec s = add(p, t->a, -1);
            float u = f * dot(s, h);
            if (u < 0 || u > 1)
                continue;
            vec q = cross(s, t->e1);
            float w = f * dot(d, q);
            if (w < 0 || u + w > 1)
                continue;
            if (f * dot(t->e2, q) > 1e-4f)
                return 1;
        }
    }
    return 0;
}

static float halton(int i, int base) {
    float f = 1, r = 0;
    for (i++; i > 0; i /= base)
        f /= base, r += f * (i % base);
    return r;
}
static vec keys[FLOOR_TURNS][WINDOW], sky[SKY];
static void directions(void) {
    for (int t = 0; t < FLOOR_TURNS; t++) {
        const float a = 2 * (float)M_PI * t / FLOOR_TURNS, flat = sqrtf(1 - KEY_UP * KEY_UP);
        const vec n = v(flat * cosf(a), flat * sinf(a), KEY_UP), side = unit(cross(v(0, 0, 1), n)),
                  over = cross(n, side);
        for (int i = 0; i < WINDOW; i++)
            keys[t][i] =
                unit(add(add(n, side, KEY_WIDE * (2 * halton(i, 2) - 1)), over, KEY_TALL * (2 * halton(i, 3) - 1)));
    }
    /* Evenly over the whole ball. */
    for (int i = 0; i < SKY; i++) {
        float z = 1 - 2 * (i + 0.5f) / SKY, r = sqrtf(1 - z * z), a = i * 2.39996323f;
        sky[i] = v(r * cosf(a), r * sinf(a), z);
    }
}
static uint8_t byte(float x) {
    return (uint8_t)(x <= 0 ? 0 : x >= 1 ? 255 : x * 255 + 0.5f);
}

/** Light of the room from above, and what the table throws back from below: 0 to 1 each. */
static void room(vec p, vec n, int but, int only, float *up, float *down) {
    float all_up = 0, all_down = 0, open_up = 0, open_down = 0;
    for (int i = 0; i < SKY; i++) {
        const vec d = sky[i];
        float c = dot(d, n);
        if (c <= 0.02f)
            continue;
        if (d.z > 0)
            all_up += c;
        else
            all_down += c;
        if (blocked(p, d, but, only))
            continue;
        if (d.z > 0) {
            open_up += c;
            continue;
        }
        /* The table close to the car lies in its shadow: it throws less back. */
        const float s = p.z / -d.z, x = p.x + d.x * s, y = p.y + d.y * s, out = fmaxf(fabsf(x) - 45, fabsf(y) - 62);
        open_down += c * (0.18f + 0.82f * fminf(fmaxf((out + 14) / 60, 0), 1));
    }
    *up = open_up / (all_up + all_down);
    *down = open_down / (all_up + all_down);
}
static float window(vec p, vec n, int turn, int but, int only, int with_slant) {
    float sum = 0, whole = 0;
    for (int i = 0; i < WINDOW; i++) {
        const vec d = keys[turn][i];
        const float c = with_slant ? dot(d, n) : 1;
        whole += with_slant == 2 ? c : 1;
        if (c > 0 && !blocked(p, d, but, only))
            sum += c;
    }
    return sum / whole;
}

/* -------------------------------------------------------------------------------------------------------------- work
 * for several hands */

static void (*job)(int);
static int jobs, next_job;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static void *hand(void *unused) {
    (void)unused;
    for (;;) {
        pthread_mutex_lock(&lock);
        int i = next_job;
        next_job += 64;
        pthread_mutex_unlock(&lock);
        if (i >= jobs)
            return NULL;
        for (int k = i; k < i + 64 && k < jobs; k++)
            job(k);
    }
}
static void share(void (*f)(int), int n) {
    pthread_t all[THREADS];
    job = f;
    jobs = n;
    next_job = 0;
    for (int i = 0; i < THREADS; i++)
        pthread_create(&all[i], NULL, hand, NULL);
    for (int i = 0; i < THREADS; i++)
        pthread_join(all[i], NULL);
}

static float *raw;
static uint8_t *seen;
static void cull_one(int t) {
    const float *r = raw + 10 * t;
    if (r[9] >= 7) {
        seen[t] = 1;
        return;
    } /* what turns shows all its sides */
    const vec a = v(r[0], r[1], r[2]), b = v(r[3], r[4], r[5]), c = v(r[6], r[7], r[8]),
              n = unit(cross(add(b, a, -1), add(c, a, -1)));
    static const float spots[7][2] = {{.333f, .333f}, {.1f, .1f},  {.8f, .1f}, {.1f, .8f},
                                      {.45f, .45f},   {.1f, .45f}, {.45f, .1f}};
    for (int k = 0; k < 7; k++) {
        const vec p = add(add(add(a, add(b, a, -1), spots[k][0]), add(c, a, -1), spots[k][1]), n, 0.01f);
        for (int i = 0; i < SKY; i++)
            if (sky[i].z > -0.02f && dot(sky[i], n) > 0.03f && !blocked(p, sky[i], -1, -1)) {
                seen[t] = 1;
                return;
            }
    }
}

static float *corner;
static uint8_t *lit;
/* For each corner: room, table, then the window from 16 sides. A corner of a wheel: how open it is within its own
 * wheel. */
static void corner_one(int i) {
    const float *c = corner + 7 * i;
    const vec n = v(c[3], c[4], c[5]), p = add(v(c[0], c[1], c[2]), n, 0.12f);
    const int g = (int)c[6];
    uint8_t *out = lit + (2 + TURNS) * i;
    float up, down;
    if (g >= 7) {
        room(p, n, -1, g, &up, &down);
        out[0] = byte(up + down);
        float all, rest;
        room(p, n, -1, -1, &all, &rest);
        out[1] = byte(all + rest);
        return;
    }
    room(p, n, -1, -1, &up, &down);
    out[0] = byte(up);
    out[1] = byte(down);
    for (int t = 0; t < TURNS; t++)
        out[2 + t] = byte(window(p, n, t * FLOOR_TURNS / TURNS, -1, -1, 1));
}
#define LEAN (3 * (float)M_PI / 180)
static vec stands(float x, float y, float z) {
    const float u = y - 60, w = z - 14.75f;
    return v(u * cosf(LEAN) - w * sinf(LEAN), 50 - x, u * sinf(LEAN) + w * cosf(LEAN) + 32.5f);
}
static uint8_t *board;
static void board_one(int i) {
    const int x = i % BOARD_X, y = i / BOARD_X;
    const vec n = v(-sinf(LEAN), 0, cosf(LEAN)),
              p = stands((x + 0.5f) * 100 / BOARD_X, (y + 0.5f) * 120 / BOARD_Y, 0.06f);
    float up, down;
    room(p, n, -1, -1, &up, &down);
    board[i] = byte(up);
    for (int t = 0; t < TURNS; t++)
        board[(t + 1) * BOARD_X * BOARD_Y + i] = byte(window(p, n, t * FLOOR_TURNS / TURNS, -1, -1, 2));
}
static uint8_t *ground;
static void ground_one(int i) {
    const int high = i / (FLOOR * FLOOR), k = i % (FLOOR * FLOOR), x = k % FLOOR, y = k / FLOOR;
    const vec n = v(0, 0, 1);
    const vec p = v(((x + 0.5f) / FLOOR * 2 - 1) * FLOOR_HALF, ((y + 0.5f) / FLOOR * 2 - 1) * FLOOR_HALF,
                    0.02f - (high ? LIFT : 0));
    uint8_t *out = ground + high * (FLOOR_TURNS + 1) * FLOOR * FLOOR;
    float up, down;
    room(p, n, -1, -1, &up, &down);
    out[k] = byte(up / (up + down > 0 ? 1 : 1));
    for (int t = 0; t < FLOOR_TURNS; t++)
        out[(t + 1) * FLOOR * FLOOR + k] = byte(window(p, n, t, -1, -1, 2));
}
/* Around each wheel, outside of it: what the rest of the car leaves of window and room. Rows: inner face, tread inside,
 * middle, outside, outer face. Layers: room, table, window from 16 sides. */
static uint8_t *wheels;
static void wheel_one(int i) {
    const int side = i / (AROUND * ROWS), k = i % (AROUND * ROWS), row = k / AROUND, a = k % AROUND;
    const float s = side ? -1 : 1, t = 2 * (float)M_PI * a / AROUND;
    static const float across[ROWS] = {-14, -9, 0, 9, 14}, out[ROWS] = {24, 33.2f, 33.2f, 33.2f, 20};
    const vec r = v(cosf(t), 0, sinf(t)),
              n = row == 0          ? v(0, -s, 0)
                  : row == ROWS - 1 ? v(0, s, 0)
                                    : r,
              p = v(r.x * out[row], s * (65 + across[row]), 32.5f + r.z * out[row]);
    float up, down;
    const int g = side ? 8 : 7;
    room(p, n, g, -1, &up, &down);
    uint8_t *to = wheels + side * AROUND * ROWS * (TURNS + 2) + k;
    to[0] = byte(up);
    to[AROUND * ROWS] = byte(down);
    for (int q = 0; q < TURNS; q++)
        to[(q + 2) * AROUND * ROWS] = byte(window(p, n, q * FLOOR_TURNS / TURNS, g, -1, 0));
}

static void *load(const char *name, long *size) {
    FILE *f = fopen(name, "rb");
    if (!f) {
        perror(name);
        exit(1);
    }
    fseek(f, 0, SEEK_END);
    *size = ftell(f);
    rewind(f);
    void *data = malloc((size_t)*size);
    if (fread(data, 1, (size_t)*size, f) != (size_t)*size) {
        perror(name);
        exit(1);
    }
    fclose(f);
    return data;
}
int main(int argc, char **argv) {
    if (argc < 4) {
        fprintf(stderr, "light cull TRIANGLES SEEN | light bake TRIANGLES CORNERS LIGHT\n");
        return 2;
    }
    long size;
    raw = load(argv[2], &size);
    n_tris = (int)(size / 40);
    centres = malloc(sizeof(float) * 3 * (size_t)n_tris);
    order = malloc(sizeof(int) * (size_t)n_tris);
    boxes = malloc(sizeof(box) * 2 * (size_t)n_tris);
    tris = malloc(sizeof(triangle) * (size_t)n_tris);
    for (int i = 0; i < n_tris; i++) {
        order[i] = i;
        for (int k = 0; k < 3; k++)
            centres[3 * i + k] = (raw[10 * i + k] + raw[10 * i + 3 + k] + raw[10 * i + 6 + k]) / 3;
    }
    n_boxes = 1;
    split(0, 0, n_tris, raw);
    for (int i = 0; i < n_tris; i++) {
        const float *r = raw + 10 * order[i];
        const vec a = v(r[0], r[1], r[2]);
        tris[i] = (triangle){a, add(v(r[3], r[4], r[5]), a, -1), add(v(r[6], r[7], r[8]), a, -1), (int)r[9]};
    }
    directions();
    FILE *f;
    if (!strcmp(argv[1], "cull")) {
        seen = calloc((size_t)n_tris, 1);
        share(cull_one, n_tris);
        f = fopen(argv[3], "wb");
        fwrite(seen, 1, (size_t)n_tris, f);
        fclose(f);
        return 0;
    }
    corner = load(argv[3], &size);
    const int corners = (int)(size / 28);
    lit = calloc((size_t)corners, 2 + TURNS);
    share(corner_one, corners);
    board = calloc(BOARD_X * BOARD_Y, TURNS + 1);
    share(board_one, BOARD_X * BOARD_Y);
    ground = calloc(FLOOR * FLOOR, 2 * (FLOOR_TURNS + 1));
    share(ground_one, 2 * FLOOR * FLOOR);
    wheels = calloc(AROUND * ROWS, 2 * (TURNS + 2));
    share(wheel_one, 2 * AROUND * ROWS);
    f = fopen(argv[4], "wb");
    fwrite(lit, 2 + TURNS, (size_t)corners, f);
    fwrite(board, BOARD_X * BOARD_Y, TURNS + 1, f);
    fwrite(ground, FLOOR * FLOOR, 2 * (FLOOR_TURNS + 1), f);
    fwrite(wheels, AROUND * ROWS, 2 * (TURNS + 2), f);
    fclose(f);
    return 0;
}
