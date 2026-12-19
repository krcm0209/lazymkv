/* jvmprep: makes this process able to start Java 8 inside the launcher's less privileged container, without
 * widening it. Called before jvm.dll is loaded (by the driver, in a _WIN32 block before
 * libbluray loads it). See jvmprep.c for what it does and why, and part 10 of the design
 * (docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md, "The preparations are a standing cost")
 * for what they cost to keep. packaging/menu-runtime/build.sh builds the driver. */
#ifndef JVMPREP_H
#define JVMPREP_H

#include <stdio.h>

/* One line per step to `out`. 0 = ready; nonzero = a step failed and the caller must not start Java. */
int jvmprep(FILE *out);

#endif
