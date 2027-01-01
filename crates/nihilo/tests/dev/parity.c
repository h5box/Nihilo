/* A pseudo terminal of Linux forgets the parity that somebody has set (drivers/tty/pty.c), and `nihilo dev --load`
 * rightly uses no port that does. Loaded before the C library this remembers it in its place, and writes each way in
 * which the port has been set to the file PARITY names, for the board at the other end, which hears nothing that comes
 * in another one. */
#include <asm/termbits.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/ioctl.h>
#include <unistd.h>

enum { FILES = 1024, KEPT = PARENB | PARODD };
static unsigned kept[FILES];

int ioctl(int fd, unsigned long what, ...) {
    static int (*theirs)(int, unsigned long, ...);
    if (!theirs)
        *(void **)&theirs = dlsym(RTLD_NEXT, "ioctl");
    va_list all;
    va_start(all, what);
    void *to = va_arg(all, void *);
    va_end(all);
    int got = theirs(fd, what, to);
    if (got < 0 || fd >= FILES)
        return got;
    struct termios2 *how = to;
    if (what == TCGETS2) {
        how->c_cflag |= kept[fd];
    } else if (what == TCSETS2 || what == TCSETSW2 || what == TCSETSF2) {
        kept[fd] = how->c_cflag & KEPT;
        char line[64];
        int n = snprintf(line, sizeof line, "%u %s\n", how->c_ospeed,
                         kept[fd] & PARENB ? kept[fd] & PARODD ? "odd" : "even" : "none");
        int file = open(getenv("PARITY"), O_WRONLY | O_CREAT | O_APPEND, 0644);
        if (file < 0 || write(file, line, n) != n)
            abort();
        close(file);
    }
    return got;
}
