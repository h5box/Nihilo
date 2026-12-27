#!/bin/bash
# The sources of VESC, a firmware for the speed controllers of brushless motors, to /opt/nihilo-vesc; as root.
# GPL-3.0: only a referee for tests, which compile it where they run. Nothing of it gets into a device or into this repository.
set -e
commit=87253a999e5a1b48315ca1260bdeacd83d8dc847
rm -rf /opt/nihilo-vesc && mkdir -p /opt/nihilo-vesc && cd /opt/nihilo-vesc
git init -q
# All but what of its interpreter for Lisp no controller has: 240 MB of documents and tests.
git sparse-checkout set --no-cone '/*' '!/lispBM/lispBM/*' /lispBM/lispBM/src/ /lispBM/lispBM/include/ /lispBM/lispBM/platform/chibios/ '/lispBM/lispBM/*.mk' /lispBM/lispBM/LICENSE
git fetch -q --depth 1 --filter=blob:none https://github.com/vedderb/bldc $commit
git checkout -q FETCH_HEAD
test "$(git rev-parse HEAD)" = $commit
rm -rf .git
sum=$(find . -type f -print0 | LC_ALL=C sort -z | xargs -0 cat -- | sha256sum)
test "$sum" = "e418f42b24259f0efefa60fc9b93fba36e50e4fc5c1e0a367abc6f2757b2d601  -"
# The tests copy all of it, whoever runs them.
chmod -R a+rX .
