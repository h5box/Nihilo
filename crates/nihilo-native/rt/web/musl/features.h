/* What the files of musl ask of its own <features.h>. */
#ifndef NH_MUSL_FEATURES_H
#define NH_MUSL_FEATURES_H
#define weak __attribute__((__weak__))
#define hidden __attribute__((__visibility__("hidden")))
/* A Mac has no second name for a function, and nobody here asks for one (`drem`): it is only declared. */
#define weak_alias(old, new) extern __typeof(old) new
#endif
