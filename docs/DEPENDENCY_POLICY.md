# Dependency Policy

> **Audience:** Development team, DevOps, security reviewers, and release managers.
>
> **Scope:** How the project manages build dependencies (Rust crates, npm packages, GitHub Actions, system tools) to minimize supply chain risk while keeping up with security patches.

---

## 1. GitHub Actions: Commit SHA Pinning

### 1.1 Requirement: Every action ref must be a full 40-character commit SHA

GitHub Actions workflows must pin all `uses:` references to **full commit SHAs** (not floating tags like `v1` or `v2.0`). Floating tags can be retagged or repointed to malicious code, allowing unauthorized code to run with workflow permissions.

**Before (incorrect):**
```yaml
- uses: actions/checkout@v7              # ❌ Floating tag, vulnerable to retagging
- uses: docker/build-push-action@v6      # ❌ Retagging risk
```

**After (correct):**
```yaml
- uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7
- uses: docker/build-push-action@10e90e3645eae34f1e60eeb005ba3a3d33f178e8 # v6
```

**Why:** An attacker who controls or compromises an action repository can repoint or rerelease tags (e.g., re-tag commit X as `v1`). Jobs that use `v1` will then execute the attacker's code with the workflow's permissions, potentially accessing secrets, modifying artifacts, or pushing malicious code to the repo.

**Enforcement:**

- CI workflow includes an `actionlint` linting job (`.github/workflows/ci.yml` → `lint-workflows` job) that fails if any `uses:` refs lack a full commit SHA.
- Failure blocks merge to `main`, so floating refs cannot land.
- Dependabot will file PRs to update action versions; reviewers must ensure the commit SHA is preserved and the version tag is added as a comment.

### 1.2 When and how to update actions

#### 1.2.1 Routine: minor/patch updates via Dependabot

Dependabot automatically scans `.github/workflows/*.yml` weekly and files PRs for updates:

1. **Review the PR:**
   - Check the GitHub release notes for the action's new version.
   - If it's a critical security fix, approve promptly.
   - If it's routine maintenance, batch with other minor updates.

2. **Verify the commit SHA:**
   - Dependabot will propose a new commit SHA (e.g., `abc123...` → `def456...`).
   - Confirm the action's GitHub release page lists the new commit SHA as the official release tag.
   - Do **not** manually revert to a floating tag.

3. **Merge:**
   - Approve and merge once CI passes.
   - The commit SHA and version tag will be in the final merged code.

#### 1.2.2 Major updates: manual review and testing

If an action has a major version bump (e.g., `v3` → `v4`), the update may introduce breaking changes:

1. **Read the migration guide** in the action's repository.
2. **Test locally:**
   - Clone a feature branch with the new action version.
   - Run the workflow manually (via `workflow_dispatch` trigger, if available).
   - Verify all downstream jobs produce the expected output.

3. **Merge to a release branch first** (not directly to `main`):
   - Create a `release/v1.2.3` branch with the update.
   - Run the full CI suite.
   - If all checks pass, then merge to `main`.

#### 1.2.3 Emergency: out-of-band updates

If a critical security vulnerability is disclosed in a pinned action:

1. **Immediate:** Activate the emergency response plan:
   - Pin the action to the latest patched commit SHA.
   - Commit and push directly (or file an urgent PR).
   - Notify the team on Slack / email.

2. **Follow up:** File a Dependabot PR once the emergency subsides, so dependency management is normalized.

### 1.3 Procedure: Resolving a floating tag to a commit SHA

To find the commit SHA for a tag, use the GitHub API:

```bash
# Get the commit SHA for actions/checkout@v7
curl -s https://api.github.com/repos/actions/checkout/git/ref/tags/v7 | jq '.object.sha'

# For annotated tags, fetch the commit SHA from the tag object
curl -s https://api.github.com/repos/actions/checkout/git/tags/<TAG_SHA> | jq '.object.sha'
```

Or use the script provided in `.github/scripts/resolve_actions.py`:

```bash
python3 .github/scripts/resolve_actions.py --action actions/checkout --ref v7
# Output: actions/checkout@v7 -> 3d3c42e5aac5ba805825da76410c181273ba90b1
```

---

## 2. Cargo (Rust) Dependencies

### 2.1 Semver ranges: use `^` (caret) for public releases

Rust dependencies should use **caret ranges** (`^`) in `Cargo.toml`:

```toml
[dependencies]
serde = "^1.0"       # ✓ Allows 1.x.y; will not auto-upgrade to 2.x (breaking change)
tokio = "^1.40"      # ✓ Allows 1.40.x and 1.41.x, etc., but not 2.x
soroban-sdk = "21.0" # ✓ Exact version (no semver operator); use for workspace consistency
```

**Why:** Caret ranges allow patch and minor updates (security fixes and new features) while blocking major versions that may introduce breaking changes. Exact versions ensure reproducibility when precision is critical (e.g., contracts and SDKs).

### 2.2 Dependency audit: `cargo audit` and `cargo deny`

Before every release and at least weekly:

```bash
# Check for known security advisories
cargo audit --deny warnings

# Check licenses, bans, advisories (see deny.toml)
cargo deny check

# List outdated packages
cargo outdated
```

The CI workflow (`.github/workflows/ci.yml` → `fmt-build-test` job) runs both `cargo audit` and `cargo deny` on every PR and push to `main`.

**Fail criteria:**

- `cargo audit` with any advisory-level finding → build fails.
- `cargo deny` advisory match without an explicit allowlist entry → build fails.
- Outdated packages with no known issues → warning only (not a blocker).

### 2.3 Advisory allowlist and sync check

Security advisories can be allowlisted in `deny.toml`. When an advisory is added to the allowlist, it **must** also be recorded in the `cargo audit` ignore list to keep the two in sync.

The CI step `check advisory ignore sync` (in `fmt-build-test` job) runs:

```bash
python3 scripts/check_advisory_ignore_sync.py
```

This script verifies that:
- Every advisory ignored in `deny.toml` is also in the `cargo audit` ignore list.
- Every advisory in the `cargo audit` ignore list is also in `deny.toml`.

**Mismatch → build fails**, preventing drift between the two tools.

### 2.4 Dealing with blocked or outdated dependencies

If a dependency has an unresolved CVE or is unmaintained:

1. **Consider alternatives:**
   - Search crates.io and GitHub for maintained drop-in replacements.
   - Run the same audit checks on the replacement.

2. **If no alternative exists:**
   - Request or contribute a patch to the upstream project.
   - Use an allowlist entry with a detailed comment explaining the risk and timeline for resolution.
   - Set a quarterly reminder to revisit the issue.

3. **Document the exception:**
   - Add a comment to `deny.toml` with the issue URL and expected resolution date.
   - Update `docs/DEPENDENCY_POLICY.md` (this file) with any exceptions requiring ongoing monitoring.

---

## 3. npm (Node.js) Dependencies

### 3.1 Use `package-lock.json` for reproducible installs

All npm packages must be installed using `npm ci` (clean install) in CI and reproducible builds:

```bash
npm ci  # Uses package-lock.json; reproducible and fast
npm install  # Modifies package-lock.json; use locally to add/update packages
```

**Why:** `package-lock.json` locks exact versions of all transitive dependencies. Using `npm ci` ensures that builds are reproducible across machines and CI runs. This is critical for release artifacts (frontend, SDK distributions, examples).

### 3.2 Version range strategy

Use **caret ranges** (`^`) for `package.json`:

```json
{
  "dependencies": {
    "react": "^18.0.0",
    "typescript": "^5.0.0"
  }
}
```

**Why:** Caret ranges allow patch and minor updates while blocking major versions. This encourages pulling in security fixes while giving explicit review control for breaking changes.

### 3.3 Dependabot for npm

Dependabot scans `package*.json` files weekly and files separate PRs for each ecosystem:

- `/sdk-ts/package.json` and `/sdk-ts/package-lock.json`
- `/sdk/package.json` and `/sdk/package-lock.json`
- `/frontend/package.json` and `/frontend/package-lock.json`

**Procedure:**
1. Review the PR; check for breaking changes in the release notes.
2. Run `npm ci` and test locally (or wait for CI to pass).
3. Merge once tests pass.

### 3.4 Dealing with npm CVEs

If `npm audit` flags a vulnerability:

```bash
npm audit fix  # Attempts to auto-upgrade to a patched version
npm audit      # Shows remaining issues
```

If a fix is not available:
- Document the issue in a comment in the relevant `package.json`.
- Use an `npm audit ignore` entry if the risk is acceptable (rarely; prefer fixing).
- Create a follow-up issue to track resolution.

---

## 4. System Dependencies and Tools

### 4.1 Pinned toolchain and tool versions

The project uses:

- **Rust:** Version pinned in `rust-toolchain.toml` (currently `stable`).
- **Node.js:** Version pinned in workflow and `.nvmrc` (currently `20` and `22`).
- **Python:** Version pinned in workflow (currently `3.12`).
- **Stellar CLI:** Version pinned via `--locked` flag in `cargo install stellar-cli`.
- **Cargo tools:** `cargo audit`, `cargo-deny`, `cargo-llvm-cov`, etc., installed with `--locked` flag.

**Why:** Pinning ensures reproducibility and prevents unexpected changes in behavior or output format.

### 4.2 Container images and Docker

Docker images used in workflows must also be pinned:

- `ubuntu-latest` → Safe because GitHub maintains a pinned base image for each runner.
- Custom images in `Dockerfile` → Must specify exact base image tags (not `latest`):

```dockerfile
FROM rust:1.75-alpine AS builder  # ✓ Exact version
FROM node:20-slim AS runtime      # ✓ Exact version
```

---

## 5. Release Build Verification

### 5.1 Pre-release checklist

Before tagging a release, verify:

1. **All audit checks pass:**
   ```bash
   cargo audit --deny warnings
   cargo deny check
   npm audit  # for SDK packages
   ```

2. **Workflow linting passes:**
   ```bash
   actionlint .github/workflows/*.yml
   ```

3. **All action refs in workflows are pinned commit SHAs** (grep check):
   ```bash
   grep -E 'uses: .*@v[0-9]+' .github/workflows/*.yml && echo "FAIL" || echo "PASS"
   ```

4. **Contract metadata is up to date:**
   ```bash
   python3 scripts/validate_build_metadata.py --lib escrow/src/lib.rs
   python3 scripts/validate_schema_version_matrix.py
   ```

5. **Test coverage and build checks pass locally:**
   ```bash
   cargo test --workspace
   cargo build --target wasm32-unknown-unknown --release
   npm test --prefix frontend
   ```

### 5.2 Governance approval

All release PRs (including dependency bumps to `main`) require:
- At least 2 independent code reviews.
- All CI checks passing (including action linting).
- Security team approval for major version updates or critical CVE patches.

---

## 6. Monitoring and Alerts

### 6.1 Automated monitoring

- **Dependabot:** Files PRs for new versions weekly (`.github/dependabot.yml`).
- **GitHub Security Advisories:** Notifications for CVEs affecting our dependencies.
- **CI workflow:** Runs `cargo audit` on every push and PR; fails on advisories.

### 6.2 Quarterly dependency health review

Every quarter, review:

1. **Outstanding Dependabot PRs:** Any PRs stalled or blocked?
2. **Outdated packages:** Run `cargo outdated` and assess whether minor/patch updates are worth batching.
3. **Dependency tree bloat:** Use `cargo tree` to identify unused or transitive dependencies.
4. **Security advisories:** Check whether any old allowlist entries can be removed (upstream fixed the issue).

---

## 7. Appendix: Common Scenarios

### Q: A new CVE is published for a dependency we use. What do I do?

**A:** 

1. **Immediate (< 1 hour):** Run `cargo audit` or `npm audit` to verify we're affected.
2. **Short term (< 24 hours):**
   - Check if an upstream patch exists (usually published within hours of CVE disclosure).
   - If yes, upgrade locally and test.
   - If no, file an urgent PR with the fix or an allowlist entry explaining the risk.
3. **Follow-up:** Monitor the upstream project's security releases.

### Q: Dependabot filed a PR but it's a major version update and I'm worried about breaking changes.

**A:**

1. Read the upstream migration guide.
2. Test on a feature branch with the new version.
3. If significant changes are needed, do a staged rollout:
   - Merge to `develop` / `release/*` branch first.
   - Gather feedback and test for a week.
   - Then merge to `main`.
4. If breaking changes are too risky, close the PR and file an issue to track the upgrade for a later release.

### Q: An action I use is deprecated or unmaintained. What should I do?

**A:**

1. Find a maintained alternative (search GitHub and the community).
2. Test the replacement in a feature branch.
3. Update all workflows to use the new action.
4. Notify the team and document the change in `CHANGELOG.md`.

### Q: Can I use a floating tag like `actions/checkout@main`?

**A:**

No. Floating tags (including branches like `main`) are even more risky than semver tags because:
- They can be force-pushed to arbitrary commits.
- They are updated frequently without notice.
- An attacker can compromise the branch and affect all users immediately.

Always use a full commit SHA. If you need to follow the latest changes from an action, use a digest-based tag with a comment noting the upstream version.

---

## References

- **GitHub Actions security:** https://docs.github.com/en/actions/security-guides/security-hardening-for-github-actions
- **actionlint:** https://github.com/rhysd/actionlint
- **Cargo audit:** https://docs.rs/cargo-audit/latest/cargo_audit/
- **cargo-deny:** https://embarkstudios.github.io/cargo-deny/
- **Dependabot:** https://docs.github.com/en/code-security/dependabot
- **npm audit:** https://docs.npmjs.com/cli/audit
- **Semantic Versioning:** https://semver.org/

