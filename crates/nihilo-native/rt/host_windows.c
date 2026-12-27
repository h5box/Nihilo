/* host_windows.c - Windows: requests come through standard input and answers go through standard output. See
 * windows/base.c for what it is linked with. */
#include "host.h"

#include <stdint.h>

/* As in processthreadsapi.h, fileapi.h, errhandlingapi.h and winnt.h. */
typedef void *handle;
typedef struct exception_record {
    uint32_t code, flags;
    struct exception_record *next;
    void *address;
} exception_record;
typedef struct exception_pointers {
    exception_record *record;
    void *context;
} exception_pointers;

__declspec(dllimport) handle GetStdHandle(uint32_t which);
__declspec(dllimport) int ReadFile(handle from, void *to, uint32_t size, uint32_t *read, void *overlapped);
__declspec(dllimport) int WriteFile(handle to, const void *from, uint32_t size, uint32_t *written, void *overlapped);
__declspec(dllimport) handle GetCurrentProcess(void);
__declspec(dllimport) int GetProcessTimes(handle process, uint64_t *made, uint64_t *ended, uint64_t *kernel,
                                          uint64_t *user);
__declspec(dllimport) _Noreturn void ExitProcess(uint32_t code);
__declspec(dllimport) int TerminateProcess(handle process, uint32_t code);
__declspec(dllimport) handle CreateThread(void *rights, size_t stack, uint32_t (*run)(void *), void *with,
                                          uint32_t flags, uint32_t *id);
__declspec(dllimport) void Sleep(uint32_t ms);
__declspec(dllimport) void *SetUnhandledExceptionFilter(int32_t (*filter)(exception_pointers *));
__declspec(dllimport) int SetThreadStackGuarantee(uint32_t *bytes);
__declspec(dllimport) uint32_t SetErrorMode(uint32_t mode);
/* As in winbase.h */
__declspec(dllimport) void *ConvertThreadToFiber(void *with);
__declspec(dllimport) void *CreateFiber(size_t stack, void (*run)(void *), void *with);
__declspec(dllimport) void SwitchToFiber(void *fiber);
__declspec(dllimport) void DeleteFiber(void *fiber);

#define STD_INPUT ((uint32_t) - 10)
#define STD_OUTPUT ((uint32_t) - 11)
#define STD_ERROR ((uint32_t) - 12)

static handle requests, answers, complaints;
static void (*tick_of)(void);
static void (*crash_of)(const char *);

bool nh_host_begin(void) {
    requests = GetStdHandle(STD_INPUT);
    answers = GetStdHandle(STD_OUTPUT);
    complaints = GetStdHandle(STD_ERROR);
    /* No window that asks whether to look for a solution. */
    SetErrorMode(3);
    return requests && answers && requests != (handle)-1 && answers != (handle)-1;
}

bool nh_host_read(void *to, size_t size) {
    for (uint8_t *at = to; size;) {
        uint32_t n = 0, most = size < 1 << 30 ? (uint32_t)size : 1 << 30;
        if (!ReadFile(requests, at, most, &n, NULL) || n == 0) {
            return false;
        }
        at += n;
        size -= n;
    }
    return true;
}

static bool write_all(handle to, const void *from, size_t size) {
    for (const uint8_t *at = from; size;) {
        uint32_t n = 0, most = size < 1 << 30 ? (uint32_t)size : 1 << 30;
        if (!WriteFile(to, at, most, &n, NULL)) {
            return false;
        }
        at += n;
        size -= n;
    }
    return true;
}

bool nh_host_write(const void *from, size_t size) {
    return write_all(answers, from, size);
}

void nh_host_cry(const char *text, size_t size) {
    if (!write_all(complaints, text, size)) {
        nh_host_end(4);
    }
}

void nh_host_end(int code) {
    /* At once, whatever other threads do. */
    TerminateProcess(GetCurrentProcess(), (uint32_t)code);
    ExitProcess((uint32_t)code);
}

static uint32_t keep_time(void *nothing) {
    (void)nothing;
    uint64_t made, ended, kernel, user, next = 2500000;
    for (;;) {
        Sleep(20);
        /* In units of 100 ns. */
        if (GetProcessTimes(GetCurrentProcess(), &made, &ended, &kernel, &user) && kernel + user >= next) {
            next = kernel + user + 2500000;
            tick_of();
        }
    }
    return 0;
}

static int32_t on_crash(exception_pointers *all) {
    uint32_t code = all->record->code;
    crash_of(code == 0xC0000094 || code == 0xC0000095   ? "division by zero"
             : code == 0xC000001D || code == 0x80000003 ? "gave up"
                                                        : "access to memory that is not there");
    /* Dies of it with this code. */
    return 1;
}

void nh_host_watch(void (*tick)(void), void (*crash)(const char *)) {
    uint32_t spare = 32768;
    tick_of = tick;
    crash_of = crash;
    /* So much is left when the stack is full. */
    SetThreadStackGuarantee(&spare);
    SetUnhandledExceptionFilter(on_crash);
    CreateThread(NULL, 1 << 16, keep_time, NULL, 0, NULL);
}

nh_fiber *nh_fiber_here(void) {
    return ConvertThreadToFiber(NULL);
}
nh_fiber *nh_fiber_new(void (*run)(void *with), void *with, size_t stack) {
    return CreateFiber(stack, run, with);
}
void nh_fiber_switch(nh_fiber *from, nh_fiber *to) {
    (void)from;
    SwitchToFiber(to);
}
void nh_fiber_end(nh_fiber *f) {
    DeleteFiber(f);
}
