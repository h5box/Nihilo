#include "bus.h"

#include <string.h>

bus BUS;

void bus_new(bench *part, int port, uint8_t address) {
    BUS = (bus){.part = part, .port = port, .address = address, .hertz = 400e3, .refused = -1, .reset_at = -1};
}

static void pass(double seconds) {
    bench_run(BUS.part, bench_now(BUS.part) + (nh_time)(seconds * (double)NH_S));
}

/* Sends up to n bytes, the address first. Returns how many of them arrive before
 * something happens. */
static long arrive(long n) {
    long first = BUS.bytes, until = first + n;
    BUS.transfers++;
    if (BUS.refused >= first && BUS.refused < until)
        until = BUS.refused;
    if (BUS.reset_at >= first && BUS.reset_at < until)
        until = BUS.reset_at;
    BUS.bytes = until + (until == BUS.refused); /* that one was sent, too */
    pass((double)(BUS.bytes - first) * 9 / BUS.hertz);
    return until - first;
}

int hal_i2c_write(hal_i2c handle, uint8_t address, const uint8_t *data, size_t n) {
    (void)handle;
    if (BUS.error)
        return BUS.error;
    if ((int)n > BUS.longest)
        BUS.longest = (int)n;
    long whole = (long)n + 1, arrived = arrive(address == BUS.address ? whole : 1);
    if (address != BUS.address)
        return HAL_ENACK;
    bool reset = arrived < whole && BUS.bytes == BUS.reset_at;
    int taken = arrived ? bench_i2c_write(BUS.part, BUS.port, data, (int)arrived - 1, !reset) : -1;
    if (reset)
        longjmp(BUS.reset, 1);
    return taken == (int)n ? HAL_OK : HAL_ENACK;
}

int hal_i2c_read(hal_i2c handle, uint8_t address, uint8_t *data, size_t n) {
    (void)handle;
    if (BUS.error)
        return BUS.error;
    long arrived = arrive(1);
    if (BUS.bytes == BUS.reset_at)
        longjmp(BUS.reset, 1);
    if (address != BUS.address || !arrived)
        return HAL_ENACK;
    if (BUS.answer) {
        memcpy(data, BUS.answer, n);
        return HAL_OK;
    }
    if (bench_i2c_read(BUS.part, BUS.port, data, (int)n) != (int)n)
        return HAL_ENACK;
    BUS.bytes += (long)n;
    pass((double)n * 9 / BUS.hertz);
    return HAL_OK;
}

void hal_sleep_ms(uint32_t ms) {
    pass(ms * 1e-3 - BUS.hurry);
}
