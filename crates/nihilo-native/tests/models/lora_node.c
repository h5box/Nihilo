/* The radio at the other end of a LoRa link. */
#include "bench.h"
#include "model/lora/lora.h"

extern const nh_model lora_node;

static bench *node(void) {
    bench *b = bench_new(&lora_node, 0);
    bench_param(b, PARAM_FREQUENCY, 868.1e6);
    bench_param(b, PARAM_SPREADING, 7);
    bench_param(b, PARAM_BANDWIDTH, 125000);
    bench_param(b, PARAM_CODING, 1);
    bench_param(b, PARAM_PREAMBLE, 8);
    bench_param(b, PARAM_PUBLIC, 0);
    bench_param(b, PARAM_POWER, 14);
    bench_stimulus(b, STIM_CONNECTED, 1);
    bench_stimulus(b, STIM_LOSS, 100);
    bench_power(b, true);
    bench_run(b, NH_S);
    return b;
}
static void type(bench *b, const char *text) {
    while (*text)
        bench_console(b, (uint8_t)*text++);
}
static const lora_frame *aired(const bench *b) {
    size_t n;
    const void *f = bench_aired(b, &n);
    CHECK(n == sizeof(lora_frame));
    return f;
}
/* What a device sends whose antenna gives `dbm`. */
static lora_frame from_device(bench *b, double dbm, const char *text) {
    lora_frame f = *aired(b);
    f.outside = false;
    f.begins = bench_now(b);
    f.dbm = dbm;
    f.size = (uint8_t)strlen(text);
    memcpy(f.data, text, f.size);
    return f;
}
static void whole(bench *b, const lora_frame *f) {
    bench_radio(b, f, sizeof *f);
    bench_run(b, lora_ends(f) + NH_MS);
}

/* 56.576 ms by the equation of page 41: 20 bytes make 43 symbols of 1.024 ms behind 12.25. */
static void sends_line_by_line(void) {
    bench *b = node();
    type(b, "twenty bytes, one by");
    size_t n;
    bench_aired(b, &n);
    CHECK(n == 0);
    type(b, "\nsecond\n");
    const lora_frame *f = aired(b);
    CHECK(f->size == 20 && f->outside && f->sync == 0x1424);
    CHECK_NEAR(f->dbm, -86, 1e-9);
    CHECK_NEAR((double)lora_length(f) * 1e-9, 56.576, 1e-6);
    bench_run(b, bench_now(b) + 56 * NH_MS);
    CHECK(aired(b)->size == 20);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(aired(b)->size == 6);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void hears_and_says_why_not(void) {
    bench *b = node();
    type(b, "x\n");
    bench_run(b, 2 * NH_S);
    lora_frame f = from_device(b, 14, "hello");
    whole(b, &f);
    CHECK(!strcmp(bench_said(b), "hello\n") && !*bench_log(b));
    bench_stimulus(b, STIM_LOSS, 139);
    f = from_device(b, 14, "too far");
    whole(b, &f);
    CHECK(strstr(bench_log(b), "arrives with -125 dBm, and at SF7 with 125 kHz it hears no less than -124 dBm"));
    bench_stimulus(b, STIM_LOSS, 137);
    f = from_device(b, 14, "near");
    whole(b, &f);
    CHECK(strstr(bench_said(b), "near\n"));
    f = from_device(b, 22, "other");
    f.sf = 9;
    whole(b, &f);
    CHECK(strstr(bench_log(b), "cannot follow a frame at 868.100 MHz, SF9"));
    /* Two at once. */
    f = from_device(b, 22, "one");
    bench_radio(b, &f, sizeof f);
    bench_run(b, bench_now(b) + NH_MS);
    f = from_device(b, 22, "two");
    whole(b, &f);
    CHECK(strstr(bench_log(b), "was damaged by another one") && !strstr(bench_said(b), "one"));
    /* Without power. */
    bench_stimulus(b, STIM_CONNECTED, 0);
    f = from_device(b, 22, "nobody");
    whole(b, &f);
    CHECK(!strstr(bench_said(b), "nobody") && bench_faults(b) == 0);
    bench_free(b);
}

int main(void) {
    sends_line_by_line();
    hears_and_says_why_not();
    return 0;
}
