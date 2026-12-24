#include "bus.h"

#include <string.h>

bus BUS;

void bus_new(bench *part, int port, uint8_t address) {
    BUS = (bus){.part = part, .port = port, .address = address, .hertz = 400e3, .refused = -1, .reset_at = -1};
}

static void pass(double seconds) {
    bench_run(BUS.part, bench_now(BUS.part) + (nh_time)(seconds * (double)NH_S));
}
static void pass_bytes(long n) {
    BUS.bytes += n;
    pass((double)n * 9 / BUS.hertz);
}

/* A few milliseconds, says hal.h, and that the bus is freed then. */
static bool is_given_up(void) {
    if (!BUS.error || !BUS.errors)
        return false;
    BUS.errors -= BUS.errors > 0;
    BUS.transfers++;
    pass(3e-3);
    return true;
}

/* How many of the next n bytes come before that one. */
static long before(long byte, long n) {
    return byte >= BUS.bytes && byte < BUS.bytes + n ? byte - BUS.bytes : n;
}

/* Like a real controller this one ends a transfer with the first byte that is not
 * acknowledged. */
static int send(uint8_t address, const uint8_t *data, size_t size, bool stop) {
    if (is_given_up())
        return BUS.error;
    long n = (long)size, refused = before(BUS.refused, n + 1), reset = before(BUS.reset_at, n + 1);
    if (BUS.limit && n > BUS.limit)
        refused = BUS.limit + 1;
    BUS.transfers++;
    BUS.longest = n > BUS.longest ? (int)n : BUS.longest;
    if (reset == 0)
        longjmp(BUS.reset, 1);
    pass_bytes(1);
    if (address != BUS.address || refused == 0)
        return HAL_ENACK;
    long arrive = (refused < reset ? refused : reset) - 1;
    int taken = bench_i2c_write(BUS.part, BUS.port, data, (int)arrive, stop && reset > n);
    if (taken < 0)
        return HAL_ENACK;
    pass_bytes(taken < n && reset > n ? taken + 1 : taken);
    if (reset <= n)
        longjmp(BUS.reset, 1);
    return taken == n ? HAL_OK : HAL_ENACK;
}

int hal_i2c_write(hal_i2c handle, uint8_t address, const uint8_t *data, size_t n) {
    (void)handle;
    return send(address, data, n, true);
}

int hal_i2c_read(hal_i2c handle, uint8_t address, uint8_t *data, size_t n) {
    (void)handle;
    if (is_given_up())
        return BUS.error;
    bool refused = before(BUS.refused, 1) == 0;
    BUS.transfers++;
    if (before(BUS.reset_at, 1) == 0)
        longjmp(BUS.reset, 1);
    pass_bytes(1);
    if (address != BUS.address || refused)
        return HAL_ENACK;
    if (!BUS.answer && bench_i2c_read(BUS.part, BUS.port, data, (int)n) < 0)
        return HAL_ENACK;
    if (BUS.answer)
        memcpy(data, BUS.answer, n);
    pass_bytes((long)n);
    return HAL_OK;
}

int hal_i2c_write_read(hal_i2c handle, uint8_t address, const uint8_t *out, size_t n, uint8_t *in, size_t m) {
    int e = send(address, out, n, false);
    return e ? e : hal_i2c_read(handle, address, in, m);
}

void hal_sleep_ms(uint32_t ms) {
    pass(ms * 1e-3 * (1 - BUS.fast) - BUS.hurry);
}
