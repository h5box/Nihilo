/* 74x244: 1A1 to 1A4 go to 1Y1 to 1Y4 while 1OE enables them, 2A1 to 2A4 to 2Y1 to 2Y4 with 2OE. To the model of
 * logic/gate they are the gates 1 to 8, whose first four have one enable pin and whose last four the other; its columns
 * are told there. */
#include "nh_model.h"

#define PIN_1A PIN_1A1
#define PIN_2A PIN_1A2
#define PIN_3A PIN_1A3
#define PIN_4A PIN_1A4
#define PIN_5A PIN_2A1
#define PIN_6A PIN_2A2
#define PIN_7A PIN_2A3
#define PIN_8A PIN_2A4
#define PIN_1Y PIN_1Y1
#define PIN_2Y PIN_1Y2
#define PIN_3Y PIN_1Y3
#define PIN_4Y PIN_1Y4
#define PIN_5Y PIN_2Y1
#define PIN_6Y PIN_2Y2
#define PIN_7Y PIN_2Y3
#define PIN_8Y PIN_2Y4
/* 2OE is a pin of its own here: numbers, so that no name stands for itself. */
enum { FIRST = PIN_1OE, SECOND = PIN_2OE };
#undef PIN_1OE
#undef PIN_2OE
#define PIN_1OE FIRST
#define PIN_2OE FIRST
#define PIN_3OE FIRST
#define PIN_4OE FIRST
#define PIN_5OE SECOND
#define PIN_6OE SECOND
#define PIN_7OE SECOND
#define PIN_8OE SECOND
#include "logic/gate/gate.c"
