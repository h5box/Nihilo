/* said.h - how a program on ST's library says what it has found, over `uart`: a name and a number in a line. The
 * status of a call is a line only if it is not HAL_OK. */
static UART_HandleTypeDef uart;

static void out(const char *t) {
    while (*t)
        HAL_UART_Transmit(&uart, (const uint8_t *)t++, 1, 10);
}
static void num(const char *name, int v) {
    char b[16];
    int i = 15;
    b[15] = 0;
    unsigned u = v < 0 ? -(unsigned)v : (unsigned)v;
    do
        b[--i] = (char)('0' + u % 10);
    while (u /= 10);
    if (v < 0)
        b[--i] = '-';
    out(name);
    out("=");
    out(b + i);
    out("\n");
}
#define TRY(x)                                                                                                         \
    do {                                                                                                               \
        HAL_StatusTypeDef e = (x);                                                                                     \
        if (e != HAL_OK)                                                                                               \
            num(#x, e);                                                                                                \
    } while (0)
