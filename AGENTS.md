# Agent Guidelines (SpecTrail)

SpecTrail is a Rust project (`spec_trail` library plus `show` and `check` binaries) with Python contract tests under `tests/contracts/` and specifications under `specs/`, `.specify/`, and `contracts/`.

These rules apply to every task in this repository. Keep this file concise; put detailed procedures in `.agents/skills/`.

## 1. Stop & Discuss First

- **Ambiguity or undecided direction**: If requirements are unclear, a task has multiple viable approaches, or trade-offs are significant, do **not** guess and proceed. Pause, present concise options with pros/cons and a recommendation, and align with the operator first.
- **Architectural divergence**: Pause and discuss before implementing if a change materially departs from the existing architecture, module boundaries, data models, `show`/`check` CLI contracts, public Rust APIs, `contracts/` schemas, or repository specifications.
- **Breaking changes & dependencies**: Confirm with the operator before introducing breaking changes (CLI flags, output format, exit codes, schemas, public APIs) or adding new crates/packages.
- **Design-level review feedback**: Do not blindly apply CodeRabbit or reviewer suggestions that require architectural changes or deviate from specifications; escalate them to the operator.

## 2. Branching & Git Safety

- **Confirm branches before coding**: Before starting implementation, confirm the base branch, new branch name (e.g., `feat/...`, `fix/...`, `docs/...`, `chore/...`), and target merge branch. Ask the operator if any is unspecified.
- **One PR, one goal**: Keep each PR focused on a single objective. Do not mix unrelated refactoring, formatting, or dependency updates; record unrelated findings under `Follow-ups`.
- **Conventional Commits**: Use `feat:`, `fix:`, `docs:`, `ci:`, `chore:`, `refactor:`, or `test:` prefixes.
- **No destructive Git operations**: Never push directly to `main`, never force-push (`--force` / `--force-with-lease`) after review starts, and never run `git reset --hard` without explicit operator approval.
- **Clean staging**: Stage only intended files. Never commit unrelated changes, submodule updates (e.g., `External/`), OS artifacts (`.DS_Store`), or secrets/credentials.
- **Incremental review commits**: Address review feedback with **new commits** instead of `amend` or `rebase` so human reviewers and CodeRabbit can inspect incremental diffs.

## 3. Specifications & Traceability

- Treat specification-to-code traceability and consistency with `specs/`, `.specify/`, and `contracts/` as core invariants.
- Do not invent requirements unsupported by repository specifications. If a spec or doc update is needed, confirm with the operator and keep it in sync.

## 4. Testing & Verification

- **Write thorough tests**: Cover happy paths, boundary/edge cases, error paths, and regressions whenever practical.
- **Never weaken tests**: Do not weaken, skip, or delete an existing test to make a change pass unless an agreed specification change requires it.
- **Testability**: If code is hard to test, consider extracting small pure functions (discuss first if it changes structure).
- **Required local checks**:
  - Rust changes: run `cargo test`, `cargo fmt --check`, and `cargo clippy --all-targets`. Do not introduce **new** formatting diffs or clippy warnings in modified files; do not reformat or fix unrelated pre-existing files in the same PR. If `cargo fmt --check` fails **only** due to pre-existing baseline diffs in unrelated files, you may proceed after verifying your changes add none and reporting the failed command and output.
  - Contract/schema changes (`contracts/manifest.schema.json`, `specs/001-spec-impl-annotations/examples/**`): run `python -m pytest tests/contracts -q`.
- **Report only executed checks**: Never claim a test or check passed unless you actually ran it. Always report exact commands, results, and any skipped checks with reasons.

## 5. Pull Requests & Human-in-the-Loop Merge

- **English PR on first push**: On the first push of a working branch, open a GitHub Pull Request with a clear English title and thorough English description using `.github/pull_request_template.md`.
- **Tests before CodeRabbit**: Verify all relevant local checks and GitHub Actions checks pass **before** requesting a CodeRabbit review (`@coderabbitai review` on the PR) — allowing only the documented baseline `cargo fmt --check` exception above once verified and reported.
- **Single source of truth for review rules**: Keep `.coderabbit.yaml` as the single source of truth for what CodeRabbit checks; do not modify it in unrelated PRs.
- **Never merge**: **Do not merge any PR** (`gh pr merge` and API merges are forbidden). A human must review and merge every PR.
- **Step-by-step workflow**: Follow [`.agents/skills/pr-workflow/SKILL.md`](.agents/skills/pr-workflow/SKILL.md) for the full procedure from branch creation through CI checks, CodeRabbit triage, and handoff.
