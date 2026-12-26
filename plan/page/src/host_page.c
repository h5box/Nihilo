/* host_page.c - the system is a web page: in the place of host_posix.c.
 *
 * A request lies ready in memory before serve.c asks for it, and an answer is left in memory. Nobody waits. */
#include "host.h"

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

uint8_t nh_page_in[1 << 16];
size_t nh_page_in_at;
uint8_t *nh_page_out;
size_t nh_page_out_size;
static size_t room;

__attribute__((import_module("page"), import_name("cry"))) void page_cry(const char *text, size_t size);
__attribute__((import_module("page"), import_name("end"))) _Noreturn void page_end(int code);

bool nh_host_begin(void) {
    return true;
}

bool nh_host_read(void *to, size_t size) {
    if (nh_page_in_at + size > sizeof nh_page_in) {
        return false;
    }
    memcpy(to, nh_page_in + nh_page_in_at, size);
    nh_page_in_at += size;
    return true;
}

bool nh_host_write(const void *from, size_t size) {
    if (size > room) {
        room = size * 2;
        nh_page_out = realloc(nh_page_out, room);
        if (!nh_page_out) {
            return false;
        }
    }
    memcpy(nh_page_out, from, size);
    nh_page_out_size = size;
    return true;
}

void nh_host_cry(const char *text, size_t size) {
    page_cry(text, size);
}

void nh_host_end(int code) {
    page_end(code);
}

/* The page watches by itself whether its worker still answers. */
void nh_host_watch(void (*tick)(void), void (*crash)(const char *)) {
    (void)tick;
    (void)crash;
}
