# Accessibility Statement

This server has no graphical interface: it is a background process that an MCP
client launches and talks to over a text protocol. Accessibility therefore
concerns the interfaces it exposes, the content it emits, and the documentation
you are reading — not a screen layout. This statement describes what is
supported, what is known to fall short, and how to report a barrier.

## Supported ways to use the server

- **Transports.** Everything the server can do is reachable over either
  transport, with identical tool, prompt, resource, and completion surfaces:
  - **stdio** (default build) — newline-delimited JSON-RPC 2.0 over stdin and
    stdout. Any MCP client can drive it, including clients operated through a
    screen reader or keyboard-only workflow on the host; the server itself adds
    no interaction model of its own.
  - **Streamable HTTP** (feature `transport-http`) — the same JSON-RPC over an
    HTTP endpoint, for web-based clients; stateless per request for MCP
    2026-07-28 clients, session-based for legacy versions; guarded by a bearer
    token and Origin/Host allowlists.
- **Output forms.** Every tool returns both machine-structured JSON
  (`structuredContent`) and a human-readable text rendering (`content[].text`,
  pretty-printed JSON); every resource is served as `application/json` text;
  prompts and completions are plain text. Nothing is conveyed only through
  formatting, colour, position, or timing.
- **Errors.** Exchange failures are returned in-band as text the reader can
  understand ("Tool execution failed (api_error): …"), with the structured
  `type` and `code` alongside; input-validation failures arrive as JSON-RPC
  errors with a message that names the fix. Nothing depends on an animation,
  a timeout, or a transient state.
- **Logging.** Diagnostics are plain text on stderr, controlled by `RUST_LOG`;
  on stdio the default keeps stderr to the startup banner only. No terminal UI,
  no colours are required to understand a message.
- **Masking disclosures.** Masked values are accompanied by a `masking_note`
  that explains what was abbreviated and how to restore it, so an abbreviation
  is never presented without its meaning.

## Supported environments

- Prebuilt binaries: Linux x86_64 (built on Ubuntu 22.04, glibc ≥ 2.35) and
  Windows x86_64 (MSVC), both with the HTTP transport included, published with
  `SHA256SUMS` under Releases.
- From source: any target supported by Rust 1.89 or newer and the dependency
  graph (see CONTRIBUTING for the pinned toolchain).
- Any MCP client, on any operating system the client and the binary support;
  the server places no requirements on the client's presentation.

## Documentation

The README, CONTRIBUTING, SECURITY, and CHANGELOG are plain Markdown rendered
by GitHub: a single heading hierarchy, fenced code blocks with a language tag,
descriptive link text, tables only for data, and no images that carry
information the text does not. The server's own strings (tool and prompt
descriptions, masking notes, error messages) are plain text with no markup.

## Known limitations

- Everything is in English; there is no localisation.
- Tool descriptions are long, and some names use protocol vocabulary
  (`uid`, `recv_window`, `TS-API-*` headers) that a reader new to exchange APIs
  may not know; the README explains the terms but the strings themselves do not.
- Masking abbreviations use an ellipsis (`first4...last3`), which some screen
  readers voice as "ellipsis" or skip; the accompanying `masking_note` states
  the shape in words.
- Error text includes machine codes (`api_error`, `params.error`) next to the
  human explanation.
- The documentation is long; there is no short-form or simplified overview yet.
- No formal WCAG conformance level is claimed for the GitHub-rendered
  documentation — GitHub's own rendering applies; the content follows the
  structural practices above.

## Reporting a barrier

If something here is hard to use with assistive technology — a client, a screen
reader, a braille display, a switch device, or keyboard-only operation — open an
issue with the **Bug report** form and prefix the title with `[Accessibility]`.
Barriers are triaged as bugs. If the report would expose credentials, personal
data, or a vulnerability, follow [SECURITY.md](SECURITY.md) instead.
