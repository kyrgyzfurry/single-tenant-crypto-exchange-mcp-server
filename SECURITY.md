# Security Policy

This project brokers access to a cryptocurrency exchange and is built on one
principle: **the client's funds come first**. Security reports are welcome and
are handled as described below.

## Supported versions

Only the latest tagged release receives security fixes. Release binaries are
published under Releases; building from `master` is always current.

## Reporting a vulnerability

Use GitHub's **private vulnerability reporting**: the **Security** tab →
**Advisories** → **Report a vulnerability**. The report is visible only to the
maintainer. Please do not open a public issue or pull request for a
vulnerability, and do not include proof-of-concept that moves funds — a
description of the steps is enough.

Helpful details: the server version (`system://status`), the transport (stdio
or HTTP), the tool or endpoint involved, the request and response shape with
secrets and personal data removed, and your assessment of the impact.

## Scope

Reports of particular interest are anything that could:

- move, lock, or lose a client's funds, or bypass the destructive-tool guards —
  validation before any HTTP request, the burn-address guard, the
  `create_code` funds-first gate, and the retry idempotency rules;
- expose API credentials or signing material, or reconstruct masked addresses
  or personal data;
- weaken the HTTP transport guards (bearer token, Origin and Host allowlists);
- let untrusted input reach the model's context in a way the masking disclosure
  policy does not disclose.

## Response

- Acknowledgement within 3 business days; an initial assessment within 7.
- Fixes ship in the next patch release where feasible; the reporter is kept
  informed and credited in the release notes unless they prefer otherwise.
- Coordinated disclosure: please allow time for a fix before publishing.

Out of scope: findings that need physical access to the operator's machine,
or that only affect an operator who has deliberately disabled a documented
safeguard.
