/* The computer that calls: until somebody answers, one packet at a time, and again after an end. */
#include "bench.h"
#include "nh_net.h"

extern const nh_model client;

static nh_packet last(const bench *b) {
    nh_packet m;
    size_t n;
    const void *f = bench_aired(b, &n);
    CHECK(nh_net_read(&m, f, n) && m.wired && m.network == 1);
    return m;
}
static void tell(bench *b, uint8_t kind, const char *text) {
    nh_packet m = {.kind = kind, .wired = true, .network = 1, .station = last(b).station};
    m.length = text ? (uint16_t)strlen(text) : 0;
    memcpy(m.data, text ? text : "", m.length);
    bench_radio(b, &m, nh_net_length(&m));
}

int main(void) {
    bench *b = bench_new(&client, 0);
    bench_param(b, PARAM_NETWORK, 1);
    bench_param(b, PARAM_ADDRESS, 120);
    bench_param(b, PARAM_HOST, 50);
    bench_param(b, PARAM_PORT, 80);
    bench_stimulus(b, STIM_CONNECTED, 1);
    bench_stimulus(b, STIM_DELAY, 5e-3);
    bench_power(b, true);
    bench_run(b, 6 * NH_MS);
    nh_packet m = last(b);
    CHECK(m.kind == NH_NET_OPEN && m.address == 0xc0a80332u && m.gateway == 0xc0a80378u && m.port == 80);
    CHECK(m.station >= NH_NET_ON_WIRE);
    /* Typed before there is a connection. */
    bench_console(b, 'a');
    tell(b, NH_NET_REFUSED, NULL);
    tell(b, NH_NET_CLOSE, NULL);
    CHECK(last(b).kind == NH_NET_OPEN);
    tell(b, NH_NET_OPENED, NULL);
    bench_console(b, 'b');
    bench_run(b, 20 * NH_MS);
    m = last(b);
    CHECK(m.kind == NH_NET_DATA && m.length == 2 && memcmp(m.data, "ab", 2) == 0);
    bench_console(b, 'c');
    bench_run(b, 40 * NH_MS);
    CHECK(last(b).kind == NH_NET_DATA && last(b).length == 2);
    tell(b, NH_NET_TAKEN, NULL);
    CHECK(last(b).length == 1 && last(b).data[0] == 'c');
    tell(b, NH_NET_DATA, "hello");
    CHECK(strcmp(bench_said(b), "hello") == 0 && last(b).kind == NH_NET_TAKEN);
    /* The device ends it: a second later it is called again. */
    tell(b, NH_NET_CLOSE, NULL);
    bench_run(b, 900 * NH_MS);
    CHECK(last(b).kind == NH_NET_TAKEN);
    bench_run(b, 1100 * NH_MS);
    CHECK(last(b).kind == NH_NET_OPEN);
    tell(b, NH_NET_OPENED, NULL);
    /* It asks every second, and gives up after five of silence. */
    for (int i = 0; i < 8; i++) {
        tell(b, NH_NET_TAKEN, NULL);
        bench_run(b, bench_now(b) + 1010 * NH_MS);
        CHECK(last(b).kind == NH_NET_ALIVE);
        tell(b, NH_NET_ALIVE, NULL);
    }
    bench_run(b, bench_now(b) + 4500 * NH_MS);
    CHECK(last(b).kind == NH_NET_ALIVE);
    bench_run(b, bench_now(b) + 1500 * NH_MS);
    CHECK(last(b).kind == NH_NET_OPEN);
    tell(b, NH_NET_OPENED, NULL);
    bench_stimulus(b, STIM_CONNECTED, 0);
    CHECK(last(b).kind == NH_NET_CLOSE);
    bench_run(b, bench_now(b) + 9 * NH_S);
    CHECK(last(b).kind == NH_NET_CLOSE && bench_faults(b) == 0);
    bench_free(b);
    return 0;
}
