/* What the files of musl ask of its own <features.h>. */
#ifndef NH_MUSL_FEATURES_H
#define NH_MUSL_FEATURES_H
#define weak __attribute__((__weak__))
#define hidden __attribute__((__visibility__("hidden")))
#define weak_alias(old, new) extern __typeof(old) new __attribute__((__weak__, __alias__(#old)))
#endif
