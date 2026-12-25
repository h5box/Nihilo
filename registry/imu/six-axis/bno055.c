/* Bosch Sensortec BNO055 after its datasheet BST-BNO055-DS000-14, revision 1.4 (June 2016): three sensors and a
 * controller that makes the attitude of the board of them, over I2C.
 *
 * How Bosch fuses, its datasheet does not say. Here it is the explicit complementary filter of Mahony, Hamel and
 * Pflimlin (IEEE Transactions on Automatic Control 53, 2008): the gyroscope carries the attitude on, and what gravity
 * and the field say pulls it back within some seconds. Without a gyroscope both say it at once. World axes are x
 * east, y north, z up, which the datasheet does not say either; where nothing is absolute, "north" is where y pointed
 * at the start.
 *
 * Not in here: UART and HID, the boot loader, the interrupts, the low power mode, the self-test on request, the power
 * modes of the single sensors, the radii that a calibration finds, soft iron, how long it stretches the clock, the
 * tolerance of the clock, the lag of the filters. What a program would miss of it is reported. */
#include "motion.h"
#include "nh_math.h"

/* Page 0 */
enum { CHIP_ID = 0, PAGE_ID = 7, DATA = 8, FIELD_DATA = 0x0e, RATE_DATA = 0x14, EULER = 0x1a, QUATERNION = 0x20 };
enum { LINEAR = 0x28, GRAVITY = 0x2e, TEMP = 0x34, CALIB_STAT, ST_RESULT, INT_STA, SYS_STATUS = 0x39 };
enum { UNIT_SEL = 0x3b, OPR_MODE = 0x3d, PWR_MODE, SYS_TRIGGER, TEMP_SOURCE, AXIS_MAP_CONFIG, AXIS_MAP_SIGN };
enum { OFFSETS = 0x55, RADII = 0x67, PAGE_0_END = 0x6b };
/* Page 1 */
enum { ACC_CONFIG = 8, MAG_CONFIG, GYR_CONFIG_0, GYR_CONFIG_1, ACC_SLEEP, GYR_SLEEP, INT_MSK = 0x0f, INT_EN };

enum { CONFIG = 0, AMG = 7, IMU, COMPASS, M4G, NDOF_FMC_OFF, NDOF };
enum { MILLI_G = 1, RADIANS_A_SECOND = 2, RADIANS = 4, FAHRENHEIT = 16, ANDROID = 128 };
enum { RESET_SYSTEM = 32, SELF_TEST = 1 };

/* Tables 0-2 and 3-6, typical values */
#define START_UP (400 * NH_MS)
#define RESET_TIME (650 * NH_MS)
#define TO_OPERATION (7 * NH_MS)
#define TO_CONFIG (19 * NH_MS)

#define G 9.80665
#define PI 3.14159265358979323846
#define DEGREE (PI / 180)
#define ACCEL_REST 0.150 /* g */
#define GYRO_REST 3.0
#define FIELD_REST 40.0 /* microtesla */
#define FIELD_STEP 0.3
/* How fast gravity and the field pull the attitude back, 1/s, and by how much an acceleration may differ from 1 g to
 * count as gravity: estimates. */
#define PULL 1.0
#define STILL 0.1

typedef struct vec {
    double x[3];
} vec;

typedef struct bno055 {
    uint8_t reg, page, own[2][128], shown[TEMP + 1 - DATA];
    int written; /* bytes since the start condition; 0: the next one is the address */
    double accel[3], gyro[3], field[3], q[4], start;
    double offset[9]; /* what is taken off when it fuses: g, microtesla, degrees a second */
    bool begun;
    nh_time ready_at, idle_at, next, next_field;
    uint64_t dice;
} bno055;

/* ------------------------------------------------------------------ attitude */

static vec cross(vec a, vec b) {
    return (vec){
        {a.x[1] * b.x[2] - a.x[2] * b.x[1], a.x[2] * b.x[0] - a.x[0] * b.x[2], a.x[0] * b.x[1] - a.x[1] * b.x[0]}};
}

static double length(vec a) {
    return sqrt(a.x[0] * a.x[0] + a.x[1] * a.x[1] + a.x[2] * a.x[2]);
}

static vec scaled(vec a, double by) {
    return (vec){{a.x[0] * by, a.x[1] * by, a.x[2] * by}};
}

static double dot(vec a, vec b) {
    return a.x[0] * b.x[0] + a.x[1] * b.x[1] + a.x[2] * b.x[2];
}

static void normalize(double q[4]) {
    double n = sqrt(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]);
    for (int i = 0; i < 4; i++)
        q[i] /= n;
}

/* The axes of the world as the board sees them. */
static void world(const double q[4], vec axis[3]) {
    double w = q[0], x = q[1], y = q[2], z = q[3];
    axis[0] = (vec){{1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)}};
    axis[1] = (vec){{2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)}};
    axis[2] = (vec){{2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)}};
}

/* From gravity and something that points north or below it. Without one of them: as it was. */
static bool attitude(vec up, vec north, double q[4]) {
    vec east = cross(north, up);
    double e = length(east), u = length(up);
    if (u < 1e-3 || e < 1e-3 * u * length(north) || length(north) < 1e-3)
        return false;
    east = scaled(east, 1 / e);
    up = scaled(up, 1 / u);
    north = cross(up, east);
    const double r[3][3] = {
        {east.x[0], east.x[1], east.x[2]}, {north.x[0], north.x[1], north.x[2]}, {up.x[0], up.x[1], up.x[2]}};
    /* Shepperd: divide by the largest of the four. */
    double trace = r[0][0] + r[1][1] + r[2][2];
    int i = 0;
    for (int k = 1; k < 3; k++)
        if (r[k][k] > r[i][i])
            i = k;
    if (trace > r[i][i]) {
        q[0] = 1 + trace;
        q[1] = r[2][1] - r[1][2];
        q[2] = r[0][2] - r[2][0];
        q[3] = r[1][0] - r[0][1];
    } else {
        int j = (i + 1) % 3, k = (i + 2) % 3;
        q[0] = r[k][j] - r[j][k];
        q[1 + i] = 1 + r[i][i] - r[j][j] - r[k][k];
        q[1 + j] = r[j][i] + r[i][j];
        q[1 + k] = r[k][i] + r[i][k];
    }
    normalize(q);
    for (int k = 0; q[0] < 0 && k < 4; k++) /* q and -q are the same: this one has w above 0 */
        q[3 - k] = -q[3 - k];
    return true;
}

/* Counter-clockwise from above, of x from the east. */
static double yaw(const double q[4]) {
    return nh_atan2(2 * (q[1] * q[2] + q[0] * q[3]), 1 - 2 * (q[2] * q[2] + q[3] * q[3]));
}

/* Turns the world about its upright axis. */
static void turn(double q[4], double by) {
    double c = nh_cos(by / 2), s = nh_sin(by / 2);
    double w = q[0], x = q[1], y = q[2], z = q[3];
    q[0] = c * w - s * z;
    q[1] = c * x - s * y;
    q[2] = c * y + s * x;
    q[3] = c * z + s * w;
}

static void fuse(bno055 *b, int mode, double seconds, vec accel, vec gyro, vec field) {
    bool turns = mode == IMU || mode >= NDOF_FMC_OFF, north = mode != IMU;
    if (!b->begun || !turns) {
        bool known = attitude(accel, north ? field : (vec){{0, 1, 0}}, b->q) ||
                     (!north && attitude(accel, (vec){{0, 0, -1}}, b->q)); /* y stands upright */
        if (known && mode == M4G) {
            if (!b->begun)
                b->start = yaw(b->q);
            turn(b->q, -b->start);
        }
        b->begun |= known;
        return;
    }
    vec axis[3], error = {{0, 0, 0}};
    world(b->q, axis);
    double a = length(accel), m = length(field);
    if (fabs(a - 1) < STILL)
        error = cross(scaled(accel, 1 / a), axis[2]);
    if (north && m > 1e-3) {
        vec unit = scaled(field, 1 / m);
        double level = nh_hypot(dot(unit, axis[0]), dot(unit, axis[1])), down = dot(unit, axis[2]);
        vec wanted;
        for (int i = 0; i < 3; i++)
            wanted.x[i] = level * axis[1].x[i] + down * axis[2].x[i];
        vec more = cross(unit, wanted);
        for (int i = 0; i < 3; i++)
            error.x[i] += more.x[i];
    }
    vec rate; /* rad/s */
    for (int i = 0; i < 3; i++)
        rate.x[i] = gyro.x[i] * DEGREE + PULL * error.x[i];
    double angle = length(rate) * seconds, w = b->q[0], x = b->q[1], y = b->q[2], z = b->q[3];
    double c = nh_cos(angle / 2), s = angle > 0 ? nh_sin(angle / 2) / angle * seconds : 0;
    double i = rate.x[0] * s, j = rate.x[1] * s, k = rate.x[2] * s;
    b->q[0] = w * c - x * i - y * j - z * k;
    b->q[1] = w * i + x * c + y * k - z * j;
    b->q[2] = w * j - x * k + y * c + z * i;
    b->q[3] = w * k + x * j - y * i + z * c;
    normalize(b->q);
}

/* ------------------------------------------------------------------- sampling */

static int mode_of(const bno055 *b) {
    return b->own[0][OPR_MODE] & 15;
}

static bool uses_accel(int mode) {
    return mode == 1 || mode == 4 || mode == 5 || mode >= AMG;
}

static bool uses_field(int mode) {
    return mode == 2 || mode == 4 || mode == 6 || mode == AMG || mode >= COMPASS;
}

static bool uses_gyro(int mode) {
    return mode == 3 || (mode >= 5 && mode <= IMU) || mode >= NDOF_FMC_OFF;
}

/* Table 3-14. How often the registers change without fusion it does not say: as often as with it. */
static double hertz(int mode) {
    return mode == COMPASS ? 20 : mode == M4G ? 50 : 100;
}

static double per_g(const bno055 *b) {
    return b->own[0][UNIT_SEL] & MILLI_G ? 1000 : 100 * G;
}

static double per_dps(const bno055 *b) {
    return b->own[0][UNIT_SEL] & RADIANS_A_SECOND ? 900 * DEGREE : 16;
}

static double limited(double x, double most, double step) {
    x = rint(x / step) * step;
    return x > most ? most : x < -most ? -most : x;
}

/* The axes of the chip become those that the program has chosen. */
static double mapped(const bno055 *b, const double *seen, int axis) {
    int from = b->own[0][AXIS_MAP_CONFIG] >> (2 * axis) & 3;
    return b->own[0][AXIS_MAP_SIGN] >> (2 - axis) & 1 ? -seen[from] : seen[from];
}

static void sense(nh_part *p, bno055 *b, int mode) {
    static const int FIELD[3] = {STIM_FIELD_X, STIM_FIELD_Y, STIM_FIELD_Z};
    static const double A_BAND[8] = {7.81, 15.63, 31.25, 62.5, 125, 250, 500, 1000};
    static const double G_BAND[8] = {523, 230, 116, 47, 23, 12, 64, 32};
    static const double M_HERTZ[8] = {2, 6, 8, 10, 15, 20, 25, 30};
    static const double M_NOISE[4] = {1.0, 0.6, 0.5, 0.3};
    static const double M_MOST[3] = {1300, 1300, 2500};
    const uint8_t *own = b->own[1];
    bool fusion = mode >= IMU;
    /* A mode of fusion chooses for itself: what the datasheet has as default. */
    uint8_t a = fusion ? 0x0d : own[ACC_CONFIG], g = fusion ? 0x38 : own[GYR_CONFIG_0];
    uint8_t m = fusion ? 0x6d : own[MAG_CONFIG];
    double most_g = 2 << (a & 3), most_dps = 2000 >> ((g & 7) > 4 ? 4 : g & 7);
    for (int i = 0; i < 3; i++) {
        if (uses_accel(mode)) /* 14 bits */
            b->accel[i] =
                limited(motion_accel(p, &b->dice, i, ACCEL_REST, 150e-6, A_BAND[a >> 2 & 7]), most_g, most_g / 8192);
        if (uses_gyro(mode))
            b->gyro[i] =
                limited(motion_gyro(p, &b->dice, i, GYRO_REST, 0.014, G_BAND[g >> 3 & 7]), most_dps, most_dps / 32768);
    }
    if (!uses_field(mode) || b->next_field > nh_now(p))
        return;
    b->next_field = nh_now(p) + motion_period(M_HERTZ[m & 7]);
    for (int i = 0; i < 3; i++) {
        double x = nh_stimulus(p, FIELD[i]) + FIELD_REST * nh_stimulus(p, STIM_FIELD_BIAS) +
                   nh_stimulus(p, STIM_NOISE) * M_NOISE[m >> 3 & 3] * motion_noise(&b->dice);
        b->field[i] = limited(x, M_MOST[i], FIELD_STEP);
    }
}

static void put(bno055 *b, int reg, double value) {
    int16_t word = motion_word(value);
    b->own[0][reg] = (uint8_t)word;
    b->own[0][reg + 1] = (uint8_t)((uint16_t)word >> 8);
}

/* Once the board has been moved as section 3.11 asks for, the chip knows how wrong its sensors are. */
static void calibrate(nh_part *p, bno055 *b, int mode) {
    int level = (int)nh_stimulus(p, STIM_CALIBRATED);
    uint8_t status = 0;
    const double wrong[3] = {ACCEL_REST * nh_stimulus(p, STIM_ACCEL_BIAS), FIELD_REST * nh_stimulus(p, STIM_FIELD_BIAS),
                             GYRO_REST * nh_stimulus(p, STIM_GYRO_BIAS)};
    const double unit[3] = {per_g(b), 16, per_dps(b)};
    const bool used[3] = {uses_accel(mode), uses_field(mode) && mode != M4G, uses_gyro(mode)};
    static const int SHIFT[3] = {2, 0, 4};
    for (int s = 0; s < 3; s++) {
        if (!used[s])
            continue;
        status |= (uint8_t)(level << SHIFT[s]);
        const double all[3] = {wrong[s], wrong[s], wrong[s]};
        for (int i = 0; i < 3 && level == 3; i++) {
            b->offset[3 * s + i] = mapped(b, all, i);
            put(b, OFFSETS + 6 * s + 2 * i, b->offset[3 * s + i] * unit[s]);
        }
    }
    b->own[0][CALIB_STAT] = (uint8_t)(status | level << 6);
}

static void publish(nh_part *p, bno055 *b, int mode, const vec seen[3]) {
    const uint8_t units = b->own[0][UNIT_SEL];
    for (int i = 0; i < 3; i++) {
        put(b, DATA + 2 * i, uses_accel(mode) ? seen[0].x[i] * per_g(b) : 0);
        put(b, FIELD_DATA + 2 * i, uses_field(mode) ? seen[1].x[i] * 16 : 0);
        put(b, RATE_DATA + 2 * i, uses_gyro(mode) ? seen[2].x[i] * per_dps(b) : 0);
    }
    double celsius = nh_stimulus(p, STIM_TEMPERATURE);
    double t = rint(units & FAHRENHEIT ? (celsius * 1.8 + 32) / 2 : celsius);
    b->own[0][TEMP] = (uint8_t)(int8_t)(t > 127 ? 127 : t < -128 ? -128 : t);
    if (mode < IMU || !b->begun)
        return;
    vec axis[3];
    world(b->q, axis);
    for (int i = 0; i < 3; i++) {
        put(b, GRAVITY + 2 * i, axis[2].x[i] * per_g(b));
        put(b, LINEAR + 2 * i, (seen[0].x[i] - axis[2].x[i]) * per_g(b));
    }
    for (int i = 0; i < 4; i++)
        put(b, QUATERNION + 2 * i, b->q[i] * 16384);
    /* Table 3-13. Clockwise is meant as for the heading: looking against the axis. For roll it does not say which way
     * is up: the way a right hand turns about y is an estimate. */
    double step = units & RADIANS ? 900 : 16 / DEGREE, round = 2 * PI;
    double heading = -yaw(b->q), lean = -axis[2].x[0];
    double pitch = nh_atan2(axis[2].x[1], axis[2].x[2]);
    heading = rint((heading < 0 ? heading + round : heading) * step);
    put(b, EULER, heading >= rint(round * step) ? 0 : heading);
    put(b, EULER + 2, nh_asin(lean > 1 ? 1 : lean < -1 ? -1 : lean) * step);
    put(b, EULER + 4, (units & ANDROID ? pitch : -pitch) * step);
}

static void go_on(nh_part *p, bno055 *b) {
    int mode = mode_of(b);
    if (b->next <= nh_now(p)) {
        double rate = hertz(mode);
        b->next += motion_period(rate);
        sense(p, b, mode);
        if (mode >= IMU)
            calibrate(p, b, mode);
        const double *raw[3] = {b->accel, b->field, b->gyro};
        vec seen[3];
        for (int s = 0; s < 3; s++)
            for (int i = 0; i < 3; i++)
                seen[s].x[i] = mapped(b, raw[s], i) - (mode >= IMU ? b->offset[3 * s + i] : 0);
        if (mode >= IMU)
            fuse(b, mode, 1 / rate, seen[0], seen[2], seen[1]);
        publish(p, b, mode, seen);
    }
    nh_wake_at(p, b->next);
}

/* The datasheet has one figure for all that measures, and the most it can be: 12.3 mA. How it divides between the
 * sensors at VDD and the controller at VDDIO is an estimate. */
static void draw(nh_part *p, const bno055 *b) {
    bool sleeps = (b->own[0][PWR_MODE] & 3) == 2;
    nh_load(p, PIN_VDD, sleeps ? 10e-6 : 5e-3);
    nh_load(p, PIN_VDDIO, sleeps ? 30e-6 : 7.3e-3);
}

static void settle(nh_part *p, bno055 *b, nh_time from) {
    int mode = mode_of(b);
    bool runs = mode != CONFIG && !(b->own[0][PWR_MODE] & 2);
    if (mode == CONFIG)
        for (int i = DATA; i < TEMP; i++)
            b->own[0][i] = 0;
    b->own[0][SYS_STATUS] = !runs ? 0 : mode >= IMU ? 5 : 6;
    b->next = runs ? from + motion_period(hertz(mode)) : NH_NEVER;
    b->next_field = 0;
    b->begun = false;
    nh_wake_at(p, b->next);
    draw(p, b);
}

static void reset(nh_part *p, bno055 *b, nh_time takes) {
    static const uint8_t ONE[] = {0x0d, 0x6d, 0x38, 0, 0, 0,    0, 0,    0, 0x14, 0x03, 0x0f,
                                  0xc0, 0x0a, 0x0b, 0, 1, 0x19, 1, 0x19, 1, 0x19, 0x04, 0x0a};
    uint64_t dice = b->dice;
    *b = (bno055){.dice = dice, .q = {1, 0, 0, 0}};
    b->ready_at = b->idle_at = nh_now(p) + takes;
    static const uint8_t ID[] = {0xa0, 0xfb, 0x32, 0x0f, 0x08, 0x03};
    for (unsigned i = 0; i < sizeof ID; i++)
        b->own[0][CHIP_ID + i] = ID[i];
    b->own[0][ST_RESULT] = 0x0f;
    b->own[0][UNIT_SEL] = ANDROID; /* the map says so, page 70 has 0 */
    b->own[0][OPR_MODE] = 0x10;
    b->own[0][TEMP_SOURCE] = 0x02;
    b->own[0][AXIS_MAP_CONFIG] = 0x24;
    for (unsigned i = 0; i < sizeof ONE; i++)
        b->own[1][ACC_CONFIG + i] = ONE[i];
    settle(p, b, nh_now(p));
}

/* ------------------------------------------------------------------ registers */

static bool writable(int page, uint8_t reg) {
    if (reg == PAGE_ID)
        return true;
    if (page)
        return (reg >= ACC_CONFIG && reg <= GYR_SLEEP) || (reg >= INT_MSK && reg < 0x20);
    return reg == UNIT_SEL || (reg >= OPR_MODE && reg <= AXIS_MAP_SIGN) || (reg >= OFFSETS && reg < PAGE_0_END);
}

/* A set of three offsets counts from its last byte on. */
static void take_offsets(bno055 *b, int s) {
    const double unit[3] = {per_g(b), 16, per_dps(b)};
    for (int i = 0; i < 3; i++) {
        const uint8_t *at = b->own[0] + OFFSETS + 6 * s + 2 * i;
        b->offset[3 * s + i] = (int16_t)(at[1] << 8 | at[0]) / unit[s];
    }
}

static void choose_mode(nh_part *p, bno055 *b, uint8_t byte) {
    int was = mode_of(b), mode = byte & 15;
    if (mode > NDOF) {
        nh_fault(p, "OPR_MODE gets %d: the chip has no such mode", mode);
        return;
    }
    if (mode == was)
        return;
    /* From one mode of operation to another it goes by way of CONFIGMODE: an estimate. */
    b->idle_at = nh_now(p) + (was != CONFIG ? TO_CONFIG : 0) + (mode != CONFIG ? TO_OPERATION : 0);
    b->own[0][OPR_MODE] = (uint8_t)(0x10 | mode);
    settle(p, b, b->idle_at);
}

static void write_register(nh_part *p, bno055 *b, uint8_t reg, uint8_t byte) {
    int page = b->page;
    bool always = reg == PAGE_ID || (page ? reg == INT_MSK || reg == INT_EN : reg == OPR_MODE);
    if (!writable(page, reg))
        return;
    if (nh_now(p) < b->idle_at && reg != PAGE_ID) {
        nh_fault(
            p, "the program writes register 0x%02x while the chip changes its mode: 19 ms to CONFIGMODE, 7 ms from it",
            reg);
        return;
    }
    if (!page && reg == SYS_TRIGGER) { /* 0x40 forgets the interrupts, of which there are none */
        if (byte & RESET_SYSTEM)
            reset(p, b, RESET_TIME);
        else if (byte & SELF_TEST)
            nh_fault(p, "the program starts the self-test: this model has none");
        return;
    }
    if (!always && mode_of(b) != CONFIG) {
        nh_fault(p, "the program writes register 0x%02x of page %d outside CONFIGMODE: the chip does not take it", reg,
                 page);
        return;
    }
    if (reg == PAGE_ID) {
        b->page = byte & 1;
        return;
    }
    if (page) {
        if (((reg == INT_MSK || reg == INT_EN) && byte & 0xec) || (reg == ACC_CONFIG && byte & 0xe0) ||
            (reg == GYR_CONFIG_1 && byte & 7) || (reg == MAG_CONFIG && (byte & 0x60) != 0x60 && byte & 0x60))
            nh_fault(p, "the program writes 0x%02x into register 0x%02x of page 1: this model lacks what that turns on",
                     byte, reg);
        b->own[1][reg] = byte;
        return;
    }
    if (reg == OPR_MODE) {
        choose_mode(p, b, byte);
        return;
    }
    if (reg == AXIS_MAP_CONFIG) {
        int x = byte & 3, y = byte >> 2 & 3, z = byte >> 4 & 3;
        if (x == 3 || y == 3 || z == 3 || x == y || y == z || x == z)
            return; /* 3.4: the one before stays */
    }
    if (reg == PWR_MODE && (byte & 3) == 1)
        nh_fault(p, "the program chooses the low power mode: this model has none");
    b->own[0][reg] = byte;
    if (reg >= OFFSETS && reg < RADII && (reg - OFFSETS) % 6 == 5)
        take_offsets(b, (reg - OFFSETS) / 6);
    if (reg == PWR_MODE)
        settle(p, b, nh_now(p));
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_pull(p, PIN_COM3, NH_HIGH);
    nh_drive(p, PIN_INT, NH_LOW);
    nh_drive(p, PIN_BL_IND, NH_Z);
    if (nh_volts(p, PIN_VDD) < 1)
        nh_fault(p, "VDDIO comes while VDD is still off: VDD has to come before it or with it (3.2)");
    reset(p, state, START_UP);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin == PIN_NRESET && !high)
        reset(p, state, RESET_TIME);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    bno055 *b = state;
    (void)port;
    if (!nh_level(p, PIN_NRESET) || nh_now(p) < b->ready_at)
        return false;
    if (!nh_level(p, PIN_NBOOT_LOAD_PIN)) {
        nh_fault(p, "nBOOT_LOAD_PIN is low: the chip stays in its boot loader");
        return false;
    }
    if (nh_level(p, PIN_PS1) || nh_level(p, PIN_PS0)) {
        nh_fault(p, "PS1 or PS0 is high: that is HID or UART, this model has I2C alone");
        return false;
    }
    if (nh_level(p, PIN_COM3)) {
        nh_fault(p, "COM3 is high: it answers at 0x29 then, and this part is described with 0x28");
        return false;
    }
    b->written = 0;
    if (read) /* what a burst reads is from one instant (3.7) */
        for (int i = 0; i < (int)sizeof b->shown; i++)
            b->shown[i] = b->own[0][DATA + i];
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    bno055 *b = state;
    (void)port;
    if (b->written == 0)
        b->reg = byte & 127;
    else if (b->written == 1)
        write_register(p, b, b->reg, byte);
    else
        nh_fault(p, "a second byte of data in one transfer: the BNO055 takes one (4.6)");
    b->written++;
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    bno055 *b = state;
    /* The next transfer that only reads begins at the address again: it is b->reg, and `written` counts on. */
    uint8_t reg = (uint8_t)((b->reg + b->written++) & 127);
    (void)p, (void)port;
    if (reg == PAGE_ID)
        return b->page;
    if (!b->page && reg == SYS_TRIGGER)
        return 0;
    return !b->page && reg >= DATA && reg <= TEMP ? b->shown[reg - DATA] : b->own[b->page][reg];
}

const nh_model bno055_model = {
    .name = "bno055",
    .state_size = sizeof(bno055),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
