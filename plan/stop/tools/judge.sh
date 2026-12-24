#!/bin/sh
# Judges the proof of a stop in one version of nihilo, in about 17 minutes on two threads:
#
#     tools/judge.sh PROGRAM REGISTRY [machines=20000 minutes=14 threads=2 from=0 profile=core,chips,all,moves,pulses near shrink]
#
# First the machines made by hand in cases/, whose truth ngspice knows, then random ones. The last two lines count:
# J021 about a net that stays alive (false proof), J020 as an error on a right machine (false alarm), and a net that
# ordinary parts keep alive with no more than a warning, as J024. All three should be 0.
# Ends with 2 if something could not be read (the result is worth nothing then), with 1 if one of the three is not 0 or
# something on which a proof rests is not named, with 0 otherwise.
set -u
home=$(cd "$(dirname "$0")/.." && pwd)
program=$1 registry=$2
shift 2
cd "$home" || exit 2
mkdir -p tmp cache
export NIHILO="$program" NIHILO_CACHE="$home/cache" TMPDIR="$home/tmp"
[ tools/stopproof -nt tools/stopproof.rs ] || nice -n 10 rustc -O --edition 2024 -o tools/stopproof tools/stopproof.rs || exit 2
NIHILO_REGISTRY="$registry" nice -n 10 python3 tools/cases.py > tmp/cases.txt
cases=$?
cat tmp/cases.txt
env -u NIHILO_REGISTRY nice -n 10 tools/stopproof judge "$program" "$@" > tmp/random.txt
random=$?
cat tmp/random.txt
echo
tail -n 1 tmp/cases.txt
tail -n 1 tmp/random.txt | sed 's/^/random machines: /'
[ $cases -gt $random ] && exit $cases
exit $random
