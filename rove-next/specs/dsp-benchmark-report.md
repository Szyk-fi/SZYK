# Native DSP benchmark comparisons

Run the accelerator bench command as before. Each invocation now sets
CRITERION_HOME to a fresh external report directory, preserving old results
and avoiding accidental comparisons with stale Criterion data. The build
cache is unchanged.

Compare the criterion-data directories printed by two successful runs:

    python3 tools/dsp_bench_report.py /tmp/old/criterion-data /tmp/new/criterion-data /tmp/comparison.json

Existing Criterion 0.5 target/criterion trees can also be supplied explicitly,
provided they represent complete runs. Do not mix machines, compiler options,
benchmark workloads, power settings or sample formats. Preserve the command logs
and record the exact Git revisions and machine configuration alongside the report.
The tool cannot verify those conditions retrospectively.

The report uses median nanoseconds per 128-frame stereo block, computes nominal
audio deadline usage and percentage changes, and checks both sample rates.
The provisional default alert threshold is 10 percent. A slowdown above that
threshold is flagged even if confidence intervals overlap; nonoverlap is
stronger evidence, not a formal significance test. Missing benchmark IDs also
trigger review. New IDs are listed separately. Exit codes: 0 no regression flagged,
1 review required, 2 invalid input. No comparison qualifies the target hardware.

Criterion's JSON layout is private implementation detail; this reader targets
the lab's Criterion 0.5 format and fails on missing or invalid fields.
See https://bheisler.github.io/criterion.rs/book/user_guide/csv_output.html.
