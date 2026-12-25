# Guest 01 Acceptance (`cortex` line, second opinion)
- **Commit**: `6c0ad16f` (newest offline-buildable ancestor of 11th train `54feda06c` / `9f325656`). Building `>= 54feda06c` offline is blocked because `Cargo.lock` added `signal-hook 0.4.6` + `signal-hook-registry 1.4.9` (not in container cache; `index.crates.io` unreachable). Release build (`cargo build --release --locked --offline -p nihilo`), 4 cores, empty `NIHILO_CACHE`.
- **README walk** (`nihilo init s --from sentinel`): `init` rc=0 (0.01s), `check` rc=0 (0.05s), `sim` rc=0 (3.37s warm; 11.20s cold), `fab` rc=0 (177.59s cold), `view` rc=0 (0.02s), `deploy` rc=0 (0.04s). Matches README (`usb.ldo` 62 C @ 50 C, 80% of 220 mistakes in 87 s, 54.8x42.8x14.9 mm, 21-50 g, 5.73 USD @ 100 pcs).
- **Determinism** (`plan/guests/results/01-sentinel.sha256`): `init --from sentinel && fab` with empty `NIHILO_CACHE` in two parent paths, 4 cores (177.59s) vs 1 core `taskset -c 0` (439.47s): **49/49 files byte-for-byte identical** (`diff -u` rc=0).
- **Examples** (fresh copies, empty `NIHILO_CACHE`, 4 cores):
  - `examples/room-climate`: `check` rc=0 (0.7s), `sim` rc=0 (11.5s, 3/3 passed), `redteam` rc=0 (166.8s, 18 mad-fw runs), `fab` rc=0 (48.5s, 113 faults; `warning[P007]` +2.2 K on `env`, matching `hw/main.nhl:4` comment).
  - `examples/wifi-lamp`: `check` rc=0 (0.0s), `sim` rc=0 (2.6s, 2/2 passed), `redteam` rc=0 (54.4s, 133/133), `fab` rc=0 (30.0s, 104 faults, 0 warnings).
  - `examples/sentinel`: `check` rc=0 (0.15s), `sim` rc=0 (11.20s, 7/7 passed, 22 promises), `redteam` rc=0 (53.58s, 305 attacks: 303 survived, 2 not judged), `fab` rc=0 (118.94s, reused 305/305 attacks).
- **All 7 MCUs** (`nihilo init` + 1 wish: `SHT40` + red alert LED > 30 C + `scenario hot for 2s` -> `check`, `sim`, `fab --draft`):
  - `ch32v003`: check 0 (0.11s), sim 0 (9.65s), draft 0 (37.46s, 40x30 mm, 25 parts, 0 missing).
  - `esp32c3`: check 0 (0.03s), sim 0 (6.43s), draft 1 (0.03s, `F001`: needs `rules { edge 0.3mm }` + `place mcu edge top`, then `enclosure { stands-out mcu }`); after following those hints, draft 0 (64.01s, 40x30 mm, 28 parts, 0 missing, 9.79 USD @ 10).
  - `rp2354a` (`Rp2354aCore`): check 0 (0.04s), sim 0 (11.50s), draft 0 (191.28s, 40x30 mm, 48 parts, 0 missing; `I006` auto-set 0.15 mm rules).
  - `stm32g031`: check 0 (0.05s), sim 0 (5.13s), draft 0 (36.06s, 40x30 mm, 28 parts, 0 missing).
  - `stm32g431`: check 0 (0.05s), sim 0 (11.30s), draft 0 (80.97s, 40x30 mm, 35 parts, 0 missing).
  - `stm32g474`: check 0 (0.06s), sim 0 (12.54s), draft 0 (98.40s, 40x30 mm, 36 parts, 0 missing).
  - `stm32f405`: check 0 (0.05s), sim 0 (7.96s), draft 0 (23.68s finish after 245/415 cached test boards; 40x30 mm, 36 parts, 0 missing, 11.62 USD @ 10).
- **`explain` & 40 mistyped commands**: 343/343 diagnostic codes + 15/15 prefixes (358/358) succeeded; 38/44 topics succeeded on `6c0ad16f` (6 failures = `01-5` five `<pkg>/hal_mcu.h` + `01-19` `mcp`, plus 15 commands missing `Usage:` = `01-19`; code-reviewed fixed in `4df923eba`). Mistyped commands: 38/40 exited non-zero (rc 1/2) with actionable hints; 2 failures on `6c0ad16f` (`sim --live=NaN` timeout, `sim --live=-1` rc=0) = `01-18` (code-reviewed fixed in `54feda06c`).
- **Surprises & README promises**:
  1. `Esp32c3Mini1` requires three manual overrides (`edge 0.3mm`, `place mcu edge`, `stands-out mcu`) to reach `fab --draft`; `Rp2354aCore` leaves `env.i2c` unwired on `6c0ad16f` (`01-22`, fixed in `b5df062f6`).
  2. `nihilo fab` reports `build/fab: 48 files` while 49 exist on disk (`manifest.json` excluded); `6c0ad16f` prints `305 survived` vs README's `303 survived, 2 not judged` (updated in `4df923eba`).
  3. `fab --draft` printed `no scenario of this source has run yet` after `sim` on `6c0ad16f` (`01-14`, fixed in `2b9f8ed6e`).
  4. Doc cross-check on `9f325656`: all 22 commands, 367 registry packages, 344 diagnostic codes, and all repo file links in `README*.md` / `docs/*.md` match cleanly.
