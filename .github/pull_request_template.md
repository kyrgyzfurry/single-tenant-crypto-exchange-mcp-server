<!-- One PR = one commit: `type(scope): summary`, with the message carrying the why. -->

## What changes

<!-- The behaviour or document that changes, and the decision it records. -->

## Checklist

- [ ] `cargo test --all-features` and `cargo clippy --all-features --all-targets -- -D warnings` pass, plus `cargo clippy --all-targets -- -D warnings` on default features.
- [ ] `cargo fmt --check` is clean.
- [ ] Test counts and coverage figures in README and CONTRIBUTING are bumped in this same commit if the gates moved.
- [ ] A `CHANGELOG.md` line was added under *Unreleased* if the change is user-visible.
- [ ] The identity snapshot is regenerated (never hand-edited) if a tool name or description, a prompt, a resource, or the server `instructions` changed.
- [ ] No secrets, credentials, or unmasked personal data anywhere in the diff.
- [ ] No destructive tool was exercised against the live exchange (`place_order`, `cancel_order`, `cancel_all_orders`, `create_withdrawal`, `create_code`, `deposit_code`, `cancel_code`, `create_deposit_address`).
- [ ] New or renamed `.md` files are whitelisted in `.gitignore` in this same commit.
