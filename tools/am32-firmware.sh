#!/bin/bash
# The sources of AM32, a firmware for the speed controllers of brushless motors, to /opt/nihilo-am32; as root.
# GPL-3.0: only a referee for tests, which compile it where they run. Nothing of it gets into a device or into this repository.
set -e
commit=c2e7fd70d5a10b6634eca35c711f03dc47a27c32
rm -rf /opt/nihilo-am32 && mkdir -p /opt/nihilo-am32 && cd /opt/nihilo-am32
git init -q
git sparse-checkout set --no-cone /Inc/ /Src/ /Mcu/g431/ /make/ '/*.mk' /Makefile /LICENSE
git fetch -q --depth 1 --filter=blob:none https://github.com/am32-firmware/AM32 $commit
git checkout -q FETCH_HEAD
test "$(git rev-parse HEAD)" = $commit
sum=$(git ls-files -z Inc Src Mcu/g431 make '*.mk' Makefile LICENSE | LC_ALL=C sort -z | xargs -0 cat -- | sha256sum)
test "$sum" = "81ad9a65faf93dc7f2828b491f5fbe7d042a7e5237f90d499be83a29ff60df3e  -"
# What git keeps for itself only root may read, and the tests copy all of it.
rm -rf .git
chmod -R a+rX .
