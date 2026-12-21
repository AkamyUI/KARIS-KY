# Workflow Security: Action Pinning and Linting

This directory contains the GitHub Actions workflows for the karis-ky escrow project. All workflow files follow strict security practices to prevent supply chain attacks.

## Key Policy: Commit SHA Pinning for Actions

**All GitHub Actions must be pinned to full 40-character commit SHAs, not floating tags.**

### Why This Matters

GitHub Actions are code that run with workflow permissions (access to repository secrets, tokens, and potentially write access). An attacker who controls or compromises an action repository can:

1. **Retagging attacks:** Repoint a tag like `v1` to malicious code, affecting all workflows that use `uses: action/name@v1`.
2. **Branch rewriting:** Force-push to branches like `main`, affecting all workflows using `uses: action/name@main`.
3. **Account takeover:** If an account is compromised, all future releases can be weaponized.

**Commit SHAs are immutable:** A specific commit SHA cannot be changed or force-pushed. Using a digest guarantees the exact code that was reviewed and tested runs in CI.

### How to Pin Actions

#### For new actions or updates:

1. Find the GitHub release page for the action (e.g., https://github.com/actions/checkout/releases).
2. Identify the commit SHA for the version you want (shown in release notes or history).
3. Add the action with the full 40-character SHA and a comment with the version:

```yaml
# Instead of this:
- uses: actions/checkout@v7

# Do this:
- uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7
```

#### Automated resolution script:

A Python utility script can resolve tags to commit SHAs:

```bash
python3 -c "
import subprocess, json, sys
org, repo, ref = sys.argv[1].split('/')
url = f'https://api.github.com/repos/{org}/{repo}/commits/{ref}'
sha = json.loads(subprocess.run(['curl', '-s', url], capture_output=True, text=True).stdout)['sha']
print(f'{sys.argv[1]} -> {sha[:40]}')
" actions/checkout/v7
```

### CI Enforcement

The `.github/workflows/ci.yml` → `lint-workflows` job includes two checks:

1. **actionlint**: General GitHub Actions linting (syntax, permissions, action inputs).
2. **Enforce action commit SHA pinning** (custom step): Fails if any workflow uses a floating tag instead of a commit SHA.

**CI will fail if any PR introduces a floating action ref.** This prevents drift and ensures all actions are pinned before merge to `main`.

### Dependabot Updates

When Dependabot files a PR to update an action, it will propose a new commit SHA. The PR review should:

1. Verify the commit SHA matches the official release.
2. Confirm the version tag is preserved in the comment.
3. Approve and merge once CI passes.

If Dependabot inadvertently reverts to a floating tag, the CI check will catch it, and the PR will not merge.

---

## Workflow Security Checklist

Before committing workflow changes:

- [ ] All `uses:` refs are full 40-character commit SHAs, not `@v1`, `@v2.0`, or `@main`.
- [ ] A comment next to each pinned action notes the original version (e.g., `# v7`).
- [ ] `permissions:` is set to the minimum required (top-level, then job-level if needed).
- [ ] Sensitive steps (e.g., git push) have clear comments explaining why they need write permissions.
- [ ] The workflow passes `actionlint` and the custom SHA pinning check.

---

## References

- **GitHub Actions Security Hardening:** https://docs.github.com/en/actions/security-guides/security-hardening-for-github-actions
- **Dependency Policy:** `docs/DEPENDENCY_POLICY.md` — Comprehensive supply chain security policy (Rust, npm, tools, etc.).
- **actionlint Project:** https://github.com/rhysd/actionlint
- **Action Format Security:** https://docs.github.com/en/actions/using-workflows/workflow-syntax-for-github-actions#jobsjob_idstepsuses

