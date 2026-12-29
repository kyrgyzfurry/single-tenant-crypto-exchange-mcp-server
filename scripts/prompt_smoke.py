#!/usr/bin/env python3
"""Headless prompt smoke: drives the stdio server over raw
newline-delimited JSON-RPC and fetches prompts/get portfolio_review.

Verifies the embedded-resource shape — or, when the upstream is unreachable or
overridden (e.g. EXCHANGE_BASE_URL=https://example.com), the degradation
text-only shape; BOTH are successes (degradation: prompts/get never fails on data
unavailability). Also times prompts/get against the three sequential tool
calls it replaces — the latency-delta input for the trading_analysis decision
(measure, don't assert).

Usage:  python3 scripts/prompt_smoke.py <path-to-server-binary>
Exit:   0 = shape verified (EMBEDDED or DEGRADED); 1 = protocol error or
        unexpected shape — paste the full output back into the task.
"""
import json
import subprocess
import sys
import time

EMBEDDED_URIS = [
    "tokenspot://balances/current",
    "tokenspot://mytrades/recent",
    "tokenspot://orders/open",
]


def fail(label, msg, payload=None):
    print(f"FAIL ({label}): {msg}")
    if payload is not None:
        print(json.dumps(payload, indent=2)[:2000])
    sys.exit(1)


def verify(resp, label, emb_resources, emb_total, emb_trailing, deg_must=(), deg_forbidden=()):
    """Assert one prompts/get result against the embedded-prompts contract.

    The mode is sniffed (any resource message => EMBEDDED, else DEGRADED), then
    the mode-specific expectations are enforced. Returns 'EMBEDDED'|'DEGRADED'.
    """
    msgs = resp.get("result", {}).get("messages")
    if not isinstance(msgs, list) or not msgs:
        fail(label, "no messages in result", resp)
    first = msgs[0]
    if first.get("role") != "user" or not str(
        first.get("content", {}).get("text", "")
    ).startswith("[System]"):
        fail(label, "first message must be the user-role [System] message", resp)

    resources = [m for m in msgs[1:] if m.get("content", {}).get("type") == "resource"]
    if resources:
        if len(resources) != emb_resources:
            fail(label, f"expected {emb_resources} embedded resource messages, got "
                        f"{len(resources)}", resp)
        uris = sorted(m["content"]["resource"]["uri"] for m in resources)
        expected = sorted(EMBEDDED_URIS[:emb_resources])
        if uris != expected:
            fail(label, f"resource URIs {uris} != expected {expected}", resp)
        for m in resources:
            res = m["content"]["resource"]
            if res.get("mimeType") != "application/json":
                fail(label, f"{res.get('uri')}: mimeType {res.get('mimeType')!r} "
                            f"!= application/json", resp)
            if not str(res.get("text", "")).strip():
                fail(label, f"{res.get('uri')}: empty resource text", resp)
            aud = m["content"].get("annotations", {}).get("audience")
            note = "ok" if aud == ["assistant"] else f"unexpected/missing: {aud!r}"
            print(f"  resource {res['uri']}: application/json, audience {note}")
        if emb_trailing and emb_trailing not in str(
            msgs[-1].get("content", {}).get("text", "")
        ):
            fail(label, f"trailing instruction must mention {emb_trailing!r}", resp)
        if len(msgs) != emb_total:
            fail(label, f"expected {emb_total} messages total, got {len(msgs)}", resp)
        mode = "EMBEDDED"
    else:
        if len(msgs) != 2:
            fail(label, "degraded text-only shape = [System] + one user message; "
                        f"got {len(msgs)}", resp)
        body = str(msgs[1].get("content", {}).get("text", ""))
        for must in deg_must:
            if must not in body:
                fail(label, f"degraded text missing {must!r}", resp)
        for banned in deg_forbidden:
            if banned in body:
                fail(label, f"degraded text must not contain {banned!r}", resp)
        mode = "DEGRADED"
    print(f"  {label}: {len(msgs)} messages, {len(resources)} resources — shape verified")
    return mode


def main():
    if len(sys.argv) != 2:
        print(__doc__)
        return 1
    proc = subprocess.Popen(
        [sys.argv[1]],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,  # logs go to stderr; stdout stays pure JSON-RPC
 # `universal_newlines` (not its 3.7+ alias `text`): the smoke must run
 # on any Python >= 3.6 — a 3.6 WSL python3 rejects
 # `text=` with TypeError while f-strings (3.6+) parse fine.
        universal_newlines=True,
        bufsize=1,
    )
    state = {"id": 0}

    def send(obj):
        proc.stdin.write(json.dumps(obj) + "\n")
        proc.stdin.flush()

    def recv(want, timeout=60.0):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            line = proc.stdout.readline()
            if not line:
                fail("io", f"server closed stdout while waiting for id={want}")
            line = line.strip()
            if not line:
                continue
            try:
                msg = json.loads(line)
            except json.JSONDecodeError:
                continue
            if msg.get("id") == want:
                return msg
        fail("io", f"timeout waiting for response id={want}")

    def request(obj):
        state["id"] += 1
        obj = {"jsonrpc": "2.0", "id": state["id"], **obj}
        t0 = time.perf_counter()
        send(obj)
        return recv(obj["id"]), time.perf_counter() - t0

 # ── 1. Handshake (legacy version echo; initialized notification) ──
    init, _ = request({
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "prompt-smoke", "version": "0.0.1"},
        },
    })
    if "error" in init:
        fail("handshake", f"initialize error: {init['error']}", init)
    info = init.get("result", {}).get("serverInfo", {})
    print(f"handshake ok — server {info.get('name', '?')} v{info.get('version', '?')}")
    send({"jsonrpc": "2.0", "method": "notifications/initialized"})

 # ── 2. prompts/get portfolio_review (default) ─────────────────────
    p1, t_embedded = request({
        "method": "prompts/get",
        "params": {"name": "portfolio_review", "arguments": {}},
    })
    if "error" in p1:
        fail("prompts/get", "protocol error — degradation must never surface as one", p1)
    mode = verify(
        p1, "default (cold)",
        emb_resources=3, emb_total=6, emb_trailing="optimization",
        deg_must=("tokenspot_get_balance_list", "symbol='all', status='new'"),
    )

 # ── 2b. Same fetch again, warm — the steady-state number ──────────
 # (every run spawns a fresh server, so fetch #1 is always the cold one:
 # first HTTPS through the pool — DNS, TLS, rustls init, possible retry)
    p1w, t_embedded_warm = request({
        "method": "prompts/get",
        "params": {"name": "portfolio_review", "arguments": {}},
    })
    if "error" in p1w:
        fail("prompts/get", "warm re-fetch protocol error", p1w)
    verify(
        p1w, "default (warm)",
        emb_resources=3, emb_total=6, emb_trailing="optimization",
        deg_must=("tokenspot_get_balance_list", "symbol='all', status='new'"),
    )

 # ── 3. prompts/get portfolio_review (include_trades=false) ────────
    p2, t_balances = request({
        "method": "prompts/get",
        "params": {"name": "portfolio_review", "arguments": {"include_trades": False}},
    })
    if "error" in p2:
        fail("prompts/get", "include_trades=false protocol error", p2)
    mode2 = verify(
        p2, "include_trades=false",
        emb_resources=1, emb_total=4, emb_trailing="excluded",
        deg_must=("tokenspot_get_balance_list",),
        deg_forbidden=("tokenspot_get_my_trades", "tokenspot_get_order_history"),
    )
    if mode2 != mode:
        print(f"note: mode flipped between calls ({mode} -> {mode2}) — flaky upstream?")

 # ── 4. The three sequential tool calls the embed replaces ─────────
    tools = [
        ("tokenspot_get_balance_list", {}),
        ("tokenspot_get_my_trades", {}),
        ("tokenspot_get_order_history", {"symbol": "all", "status": "new"}),
    ]
    t_tools = 0.0
    for name, args in tools:
        r, dt = request({"method": "tools/call", "params": {"name": name, "arguments": args}})
        t_tools += dt
        bad = "error" in r or r.get("result", {}).get("isError")
        print(f"  tool {name}: {'ok' if not bad else 'IN-BAND ERROR'} ({dt * 1000:.0f} ms)")
    proc.terminate()

 # ── 5. Report ──────────────────────────────────────────────────────
    print()
    print(f"mode:                           {mode}")
    print(f"prompts/get default (cold):     {t_embedded * 1000:7.0f} ms")
    print(f"prompts/get default (warm):     {t_embedded_warm * 1000:7.0f} ms")
    print(f"prompts/get balances-only:      {t_balances * 1000:7.0f} ms")
    print(f"3 sequential tool calls:        {t_tools * 1000:7.0f} ms")
    if mode == "EMBEDDED":
        print(f"latency delta (tools - warm):   {(t_tools - t_embedded_warm) * 1000:+7.0f} ms")
    print("SMOKE OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
