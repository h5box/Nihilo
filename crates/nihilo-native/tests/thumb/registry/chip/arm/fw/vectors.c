#include "cortex.h"

CORTEX_HANDLERS
CORTEX_HANDLER(First_IRQHandler);
CORTEX_HANDLER(Line_IRQHandler);
CORTEX_HANDLER(Last_IRQHandler);
CORTEX_HANDLER(Other_IRQHandler);

__attribute__((section(".vectors"), used)) static const cortex_vector vectors[16 + 32] = {
    CORTEX_VECTORS,
    [16 + 0] = First_IRQHandler,
    [16 + 1 ... 16 + 4] = Other_IRQHandler,
    [16 + 5] = Line_IRQHandler,
    [16 + 6 ... 16 + 30] = Other_IRQHandler,
    [16 + 31] = Last_IRQHandler,
};
