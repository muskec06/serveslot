# Contributing

Serveslot is licensed under the GNU AGPL v3 only (LICENSE), and its author
also offers it under other terms. To keep that possible:

- By opening a pull request you confirm that you wrote the change (or have
  the right to submit it), and you license it to the project under the
  AGPL v3 **and** grant the copyright holder (muskec06) a perpetual,
  worldwide, royalty-free right to use, change and relicense it under other
  terms, including proprietary ones.
- Add a `Signed-off-by:` line to each commit (`git commit -s`), as in the
  Developer Certificate of Origin (https://developercertificate.org/).

Before sending a change: `bash scripts/check.sh` must pass (fmt, clippy
-D warnings, tests, release build). Performance claims need a measurement
file in `results/` (see docs/BENCHMARKS.md).
