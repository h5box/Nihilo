/* nh_flash.h - what a program has written into the flash of its own chip.
 *
 * The image is part of the simulator and the same for everybody, so each device keeps the pages that
 * differ from it: at most as many as the package of the chip allows with `rewritable`. A page that is as
 * it was at first, erased behind the image, takes no room. */
#ifndef NH_FLASH_H
#define NH_FLASH_H

#include "nh_cpu.h"

#include <string.h>

typedef struct nh_page {
    uint32_t number; /* in the flash, from 1 on; 0 if this place is free */
    uint8_t bytes[NH_PAGE_BYTES];
} nh_page;

/* Its place, or a free one if `number` is 0; NULL if there is none. */
static inline nh_page *nh_page_with(const nh_firmware *f, const nh_page *own, uint32_t number) {
    for (uint32_t i = 0; i < f->pages; i++)
        if (own[i].number == number)
            return (nh_page *)(uintptr_t)(own + i);
    return NULL;
}

static inline uint32_t nh_piece_of_page(uint32_t at, uint32_t bytes) {
    uint32_t rest = NH_PAGE_BYTES - at % NH_PAGE_BYTES;
    return bytes < rest ? bytes : rest;
}

/* Whether any of these bytes of the image is for data, so that it may differ. */
static inline bool nh_for_data(const nh_firmware *f, uint32_t at, uint32_t bytes) {
    for (uint32_t i = 0; i < f->datas; i++)
        if (at < f->data[i].to && at + bytes > f->data[i].from)
            return true;
    return false;
}

/* Bytes from `at` on, counted from the start of the flash. */
static inline void nh_flash_get(const nh_firmware *f, const nh_page *own, uint32_t at, void *to, uint32_t bytes) {
    if (at + bytes <= f->image_size &&
        !nh_for_data(f, at, bytes)) { /* where nothing can differ, and most of what a program reads */
        memcpy(to, f->flash + at, bytes);
        return;
    }
    for (uint8_t *next = to; bytes;) {
        uint32_t n = nh_piece_of_page(at, bytes);
        const nh_page *page = nh_page_with(f, own, at / NH_PAGE_BYTES + 1);
        memcpy(next, page ? page->bytes + at % NH_PAGE_BYTES : f->flash + at, n);
        next += n, at += n, bytes -= n;
    }
}

/* What is wrong with replacing them, NULL if they are replaced. */
static inline const char *nh_flash_put(const nh_firmware *f, nh_page *own, uint32_t at, const void *from,
                                       uint32_t bytes) {
    const uint8_t *next = from;
    for (uint32_t i = 0, n; i < bytes && at + i < f->image_size; i += n) {
        uint32_t rest = f->image_size - (at + i);
        n = nh_piece_of_page(at + i, bytes - i < rest ? bytes - i : rest);
        if (!nh_for_data(f, at + i, n) && memcmp(next + i, f->flash + at + i, n) != 0)
            return "firmware that replaces a part of itself is not modelled";
    }
    while (bytes) {
        uint32_t n = nh_piece_of_page(at, bytes), number = at / NH_PAGE_BYTES, begins = number * NH_PAGE_BYTES;
        nh_page *page = nh_page_with(f, own, number + 1);
        if (!page && memcmp(next, f->flash + at, n) != 0) {
            page = nh_page_with(f, own, 0);
            if (!page)
                return "that is more than the `rewritable` flash of its package";
            page->number = number + 1;
            memcpy(page->bytes, f->flash + begins, NH_PAGE_BYTES);
        }
        if (page) {
            memcpy(page->bytes + at % NH_PAGE_BYTES, next, n);
            if (memcmp(page->bytes, f->flash + begins, NH_PAGE_BYTES) == 0)
                memset(page, 0, sizeof *page);
        }
        next += n, at += n, bytes -= n;
    }
    return NULL;
}

#endif
