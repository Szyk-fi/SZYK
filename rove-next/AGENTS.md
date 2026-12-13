# ROVE Next agent rules

Read ARCHITECTURE.md, harness/DSP-POLICY.md and harness/UPSTREAM.md. Use the upstream assess-quality-harness skill when installed. Run `python3 harness/check.py fast` after source edits and `python3 harness/check.py full` before declaring work complete. A passing prior revision is not evidence that the current revision passes.
Keep changes inside rove-next unless the user explicitly authorizes legacy edits.
Do not reduce coverage, suppress failures, silently change parameter semantics, or introduce unsafe code.
Do not modify harness policy to make your own implementation pass. Changes to quality policy, Cargo manifests, lockfile, agent hooks and baselines require separate owner review. Do not circumvent the tool gate via scripts or shell commands.
DSP callbacks must not allocate, lock, do IO or panic on invalid input. Validate on the control plane; use bounded preallocated resources.
Each new feature needs tests, explicit capability contracts and migration evidence. Report untested behavior and hardware limitations.
