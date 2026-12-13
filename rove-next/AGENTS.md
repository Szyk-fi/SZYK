# ROVE Next agent rules

Read ARCHITECTURE.md and run `python3 harness/check.py` before declaring work complete.
Keep changes inside rove-next unless the user explicitly authorizes legacy edits.
Do not reduce coverage, suppress failures, silently change parameter semantics, or introduce unsafe code.
Do not modify harness policy to make your own implementation pass. Changes to quality policy require separate owner review.
DSP callbacks must not allocate, lock, do IO or panic on invalid input. Validate on the control plane; use bounded preallocated resources.
Each new feature needs tests, explicit capability contracts and migration evidence. Report untested behavior and hardware limitations.
