/* The switch: there as long as its cable is in. */
#include "bench.h"
#include "nh_net.h"

extern const nh_model lan;

static nh_packet last(const bench *b) {
    nh_packet m;
    size_t n;
    const void *f = bench_aired(b, &n);
    CHECK(nh_net_read(&m, f, n) && m.wired && m.network == 1);
    return m;
}

int main(void) {
    size_t n;
    bench *b = bench_new(&lan, 0);
    bench_param(b, PARAM_NETWORK, 1);
    bench_stimulus(b, STIM_CONNECTED, 0);
    bench_power(b, true);
    bench_run(b, NH_S);
    bench_aired(b, &n);
    CHECK(n == 0);
    bench_stimulus(b, STIM_CONNECTED, 1);
    bench_run(b, NH_S + 2 * NH_MS);
    CHECK(last(b).kind == NH_NET_HERE);
    bench_stimulus(b, STIM_CONNECTED, 0);
    CHECK(last(b).kind == NH_NET_LEAVE);
    bench_run(b, 2 * NH_S);
    CHECK(last(b).kind == NH_NET_LEAVE);
    bench_free(b);
    return 0;
}
