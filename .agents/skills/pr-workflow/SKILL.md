---
name: pr-workflow
description: >-
  End-to-end delivery workflow for SpecTrail: confirm branches before coding,
  write thorough tests, open a detailed English PR on first push, iterate until
  tests and CI pass, request and resolve CodeRabbit reviews on GitHub via
  @coderabbitai review, and hand off for human review without merging. Use
  whenever preparing a branch, pushing changes, creating or updating a PR, or
  handling CI and CodeRabbit review feedback.
---

# PR Delivery & CodeRabbit Review Workflow

Follow this runbook for every change that goes through a GitHub Pull Request in `daikihi/SpecTrail`. Core guardrails live in `AGENTS.md`; CodeRabbit review criteria live in `.coderabbit.yaml` (do not duplicate or modify `.coderabbit.yaml` in unrelated PRs).

## Step 1: Confirm Branch Plan (Before Implementation)

1. Confirm all three items (ask the operator if any is unspecified):
   - **Base branch** (branch to cut from, e.g. `main`)
   - **Head branch** (new branch name, e.g. `feat/<topic>`, `fix/<topic>`, `docs/<topic>`, `chore/<topic>`)
   - **Target branch** (PR merge target, e.g. `main`)
2. Sync and create the branch:
   ```bash
   git fetch origin
   git checkout -b <head-branch> <base-branch>
   ```
   (If `<base-branch>` is behind `origin/<base-branch>`, align with the operator before resetting or branching directly from `origin/<base-branch>`.)
3. Check `git status -sb` so pre-existing untracked or submodule entries (e.g., `External/SpecKit`) are noted and never staged accidentally.
4. Check alignment: if requirements are ambiguous or the planned change diverges from existing architecture, public interfaces, or specifications, **stop and discuss with the operator** before writing code.

## Step 2: Implement & Write Thorough Tests

1. Keep changes minimal and strictly scoped to one goal (no unrelated refactoring, formatting, or dependency bumps).
2. Write thorough tests covering:
   - Happy paths
   - Boundary and edge cases
   - Error/invalid input paths
   - Regression cases for bugs
3. Keep `specs/`, `.specify/`, `contracts/`, and `docs/` synchronized when behavior or contracts change (confirm first if a spec change is required).
4. Run relevant local checks:
   - **Rust changes**:
     ```bash
     cargo test
     cargo fmt --check
     cargo clippy --all-targets
     ```
     *Note*: `main` currently has pre-existing formatting diffs and clippy warnings in some files, and CI does not yet run Rust tests (only `manifest-schema.yml` and `pages.yml`). Ensure **no new** formatting diffs or warnings are introduced in files you modified, and do not touch unrelated files. If `cargo fmt --check` exits non-zero **only** because of pre-existing baseline diffs in unrelated files, inspect its output to verify your modified files have no formatting diffs, record the failed command and affected unrelated files in the PR, and proceed without reformatting them.
   - **Contract/schema changes** (`contracts/manifest.schema.json`, `specs/001-spec-impl-annotations/examples/**`):
     ```bash
     python -m pytest tests/contracts -q
     ```
   - **Docs/config-only changes**: note explicitly why code tests were skipped or run lightweight checks relevant to the changed files.

## Step 3: First Push & Create an English PR

1. Stage only intended files (avoid blind `git add -A`):
   ```bash
   git add <file1> <file2> ...
   git status -sb
   ```
2. Commit with Conventional Commits (`feat:`, `fix:`, `docs:`, `ci:`, `chore:`, `refactor:`, `test:`):
   ```bash
   git commit -m "docs: add agent guidelines and PR workflow skill"
   ```
3. Push the branch:
   ```bash
   git push -u origin <head-branch>
   ```
4. Immediately create a PR on GitHub targeting `<target-branch>` with an **English** title and a thorough **English** description using `.github/pull_request_template.md`:
   - If local tests or CI are not yet verified green at the time of the first push, open the PR as a **Draft** (`--draft`) and mark it ready once checks pass (per the Step 2 baseline `cargo fmt --check` rule).
   - Fill in every section carefully: `Summary`, `Motivation`, `Changes`, `Spec Traceability`, `Testing` (exact commands and results), `Risks / Breaking Changes`, `Review Focus`, `Follow-ups`, and `Checklist`.
   ```bash
   gh pr create \
     --base <target-branch> \
     --head <head-branch> \
     --title "<type>: <concise English summary>" \
     --body-file <path-to-body.md>
   ```
   (Add `--draft` when tests are still pending.)

## Step 4: Verify Tests & CI Until Green

1. Check GitHub Actions status:
   ```bash
   gh pr checks <pr-number> --watch
   ```
   (If a PR touches only paths with no triggered workflows, `gh pr checks` may report no checks; note that explicitly.)
2. If any local test or CI check fails (other than `cargo fmt --check` failing **only** on pre-existing baseline diffs in unrelated files, verified and reported per Step 2):
   - Fix the root cause (never weaken tests unless the spec changed).
   - Re-run affected local checks.
   - Add a **new commit** and push.
   - Repeat until all relevant local checks and CI checks are green (with only that verified, reported baseline `cargo fmt --check` exception allowed).
3. Update the PR description (`gh pr edit <pr-number>`) if fixes changed behavior, scope, or test evidence.

## Step 5: CodeRabbit Review Loop (GitHub PR)

Only run this step **after** all relevant local tests and CI checks pass (allowing only the verified, reported baseline `cargo fmt --check` exception for unrelated files per Step 2).

1. If the PR is a draft, mark it ready for review:
   ```bash
   gh pr ready <pr-number>
   ```
2. Request a CodeRabbit review on the PR:
   ```bash
   gh pr comment <pr-number> --body "@coderabbitai review"
   ```
3. Wait for CodeRabbit to finish reviewing the latest commit (compare review timestamps against your latest push and `@coderabbitai review` comment so you do not act on stale feedback).
   *Note*: Because `.coderabbit.yaml` is unchanged, CodeRabbit may also post an automatic review when a PR opens. Still post `@coderabbitai review` once tests pass (if new commits were pushed or no review covers the latest SHA) so the verified state is reviewed.
4. Read all CodeRabbit feedback (issue comments, reviews, and inline comments):
   ```bash
   gh pr view <pr-number> --comments
   gh api repos/daikihi/SpecTrail/pulls/<pr-number>/reviews
   gh api repos/daikihi/SpecTrail/pulls/<pr-number>/comments
   ```
5. **Triage every finding** (do not blindly accept every suggestion):
   - **Accept**: Confirmed bug, edge case, security issue, regression, missing test directly tied to the change, or spec mismatch. Implement the smallest clean fix, add/update tests, and re-run relevant checks.
   - **Discuss**: Requires architectural change, alters a public interface/contract, conflicts with repository specifications, or involves a significant trade-off. **Stop and ask the operator** before editing.
   - **Decline / Defer**: False positive, intentional design, or out-of-scope improvement. Reply concisely in **English** explaining the reasoning (and add valid out-of-scope items to the PR's `Follow-ups` section).
6. When code/docs changes are made:
   - Commit with a **new commit** (never `amend` or `rebase` during review).
   - Push to `<head-branch>` and verify local checks + CI pass again (applying the same verified, reported baseline `cargo fmt --check` exception per Step 2).
   - Reply briefly in English to addressed review threads (referencing the fix/commit SHA).
   - Request re-review: `gh pr comment <pr-number> --body "@coderabbitai review"`.
7. **Exit criteria & safety cap**:
   - **Done**: CodeRabbit reports no remaining actionable findings on the latest commit, and every prior thread is resolved or replied to with clear rationale.
   - **Iteration cap**: Maximum **5** review rounds. If actionable findings still remain after 5 rounds (or feedback loops/contradicts itself), stop and escalate to the operator.
   - **Blocked**: If blocked by CodeRabbit rate limits, GitHub auth/permissions, or repeated timeouts, stop and report the exact blocker to the operator.

## Step 6: Hand Off for Human Review (Never Merge)

1. Ensure the PR description matches the final state (especially `Testing`, `Review Focus`, and `Follow-ups`).
2. Confirm the Definition of Done:
   - Relevant local checks and CI checks pass (exact commands/results recorded; baseline `cargo fmt --check` failures in unrelated files are acceptable only when verified that modified files add no formatting diffs and the failed command is reported).
   - CodeRabbit reviewed the verified commit and no actionable findings remain unaddressed.
   - PR title and description are accurate and in English.
   - No unrelated files, secrets, or submodule changes are included.
3. Report to the operator with:
   - PR URL and branch pair (`<head-branch>` -> `<target-branch>`)
   - Concise summary of changes
   - Exact checks executed and results
   - CodeRabbit summary (rounds run, findings fixed, declined/deferred/escalated items)
   - `Review Focus` (specific areas for human review)
4. **Never merge the PR** (`gh pr merge` is forbidden). Wait for human review and merge.
