/* own.h - before each file of musl: what its <math.h> has, and that of the models has not. */
#include "features.h"
#include <math.h>
typedef double double_t;
typedef float float_t;
double scalbn(double x, int n);
float scalbnf(float x, int n);
double remquo(double x, double y, int *quotient);
#define FP_ILOGBNAN (-1 - 0x7fffffff)
#define FP_ILOGB0 FP_ILOGBNAN
