## Summary

<!-- Briefly describe what this PR changes and why. -->

## Motivation

<!-- Link related issues/specs or explain the problem being solved. -->

## Changes

- <!-- Key change 1 -->
- <!-- Key change 2 -->

## Spec Traceability

<!-- List affected specifications (e.g., specs/, .specify/, contracts/) or write "N/A (no specification impact)". -->

## Testing

<!-- List exact commands executed and their results. Do not report checks that were not run. -->

- [ ] `cargo test` — <!-- result or N/A with reason -->
- [ ] `cargo fmt --check` — <!-- result or N/A with reason (note: touched files only if unrelated diffs exist) -->
- [ ] `cargo clippy --all-targets` — <!-- result or N/A with reason -->
- [ ] `python -m pytest tests/contracts -q` — <!-- result or N/A with reason -->
- [ ] Other: <!-- command & result -->

## Risks / Breaking Changes

<!-- Describe any breaking changes (CLI flags, output format, exit codes, schemas, public APIs), migration notes, or write "None". -->

## Review Focus

<!-- Point human reviewers to the most important files, edge cases, or trade-offs to inspect closely. -->

## Follow-ups

<!-- List out-of-scope improvements or deferred items discovered during this task, or write "None". -->

## Checklist

- [ ] Base branch, head branch, and target branch were confirmed before implementation.
- [ ] Scope is focused on a single goal (no unrelated refactoring, formatting, or submodule changes).
- [ ] Tests cover happy paths, edge/boundary cases, error paths, and regressions where applicable.
- [ ] Specifications and documentation are updated if behavior or contracts changed.
- [ ] All relevant local checks and CI checks pass before requesting `@coderabbitai review` (or `cargo fmt --check` failed only due to pre-existing baseline diffs in unrelated files, verified and reported above).
- [ ] CodeRabbit review feedback has been addressed (or declined/deferred with explanation).
