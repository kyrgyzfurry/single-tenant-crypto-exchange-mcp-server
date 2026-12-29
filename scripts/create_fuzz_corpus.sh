#!/bin/bash
# Create seed corpus directories for all fuzz targets.
# Usage: bash scripts/create_fuzz_corpus.sh
# (Twin of create_fuzz_corpus.ps1 — seed files are byte-identical:
# printf '%s' matches WriteAllText, i.e. NO trailing newline.)

set -euo pipefail

targets=(validators url_encode ws_parse prompt_args path_traversal masking tool_params ws_cache stream_name)
for t in "${targets[@]}"; do
    mkdir -p "fuzz/corpus/$t"
done

# --- validators seeds (plain strings) ---
printf '%s' 'btcusd' >  fuzz/corpus/validators/seed1.txt
printf '%s' 'BTC' >     fuzz/corpus/validators/seed2.txt
printf '%s' '' >        fuzz/corpus/validators/seed3.txt
printf '%s' 'a' >       fuzz/corpus/validators/seed4.txt
printf '%s' '1.5' >     fuzz/corpus/validators/seed5.txt
printf '%s' '-5' >      fuzz/corpus/validators/seed6.txt
printf '%s' '42' >      fuzz/corpus/validators/seed7.txt
printf '%s' 'bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq' > fuzz/corpus/validators/seed8.txt

# --- url_encode seeds (seed5/6 contain embedded newlines, like the PS backtick-n forms) ---
printf '%s' 'hello' >   fuzz/corpus/url_encode/seed1.txt
printf '%s' 'a&b' >     fuzz/corpus/url_encode/seed2.txt
printf '%s' '100%' >    fuzz/corpus/url_encode/seed3.txt
printf '%s' 'key=val' > fuzz/corpus/url_encode/seed4.txt
printf '%s' $'symbol\nbtcusd\nlimit\n100' > fuzz/corpus/url_encode/seed5.txt
printf '%s' $'a&b=c\n100%\nkey#val\nü' >  fuzz/corpus/url_encode/seed6.txt
printf '%s' 'symbol=1&limit=2' >            fuzz/corpus/url_encode/seed7.txt

# --- ws_parse seeds (JSON) ---
wsTicker='{"btcusd.ticker":{"low":"100","high":"200","last":"150","rlast":"150","at":123,"open":"140","base_volume":"10","quote_volume":"1500","sell":"151","buy":"149","price_change_percent":"5","market_cap":1000000}}'
printf '%s' "$wsTicker" > fuzz/corpus/ws_parse/seed1.json
printf '%s' '{"ext_markets.trades":{"trades":[]}}' > fuzz/corpus/ws_parse/seed2.json
printf '%s' '{"btcusdt.orderbook":{"ask":[{"price":"100","volume":"1","amount":"100","factor":"1"}],"bid":[]}}' > fuzz/corpus/ws_parse/seed3.json

# --- prompt_args seeds (JSON) ---
printf '%s' '{"symbol":"btcusd"}' > fuzz/corpus/prompt_args/seed1.json
printf '%s' '{"currency":"btc","amount":"0.1","address":"bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq"}' > fuzz/corpus/prompt_args/seed2.json

# --- path_traversal seeds ---
printf '%s' '../../etc/passwd' >      fuzz/corpus/path_traversal/seed1.txt
printf '%s' '%2e%2e%2f' >             fuzz/corpus/path_traversal/seed2.txt
printf '%s' 'system://status' >       fuzz/corpus/path_traversal/seed3.txt
printf '%s' 'tokenspot://market/btcusd' > fuzz/corpus/path_traversal/seed4.txt

# --- masking seeds ---
printf '%s' 'bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq' > fuzz/corpus/masking/seed1.txt
printf '%s' '0x71C7656EC7ab88b098defB751B7401B5f6d8976F' > fuzz/corpus/masking/seed2.txt
printf '%s' 'MXUKMKTR111HI2U1JMAP' > fuzz/corpus/masking/seed3.txt
printf '%s' '12345' > fuzz/corpus/masking/seed4.txt
printf '%s' '' >      fuzz/corpus/masking/seed5.txt

# --- tool_params seeds (JSON) ---
printf '%s' '{"symbol":"btcusd","side":"buy","volume":"0.1","type":"limit","volume_unit":"base","price":"50000"}' > fuzz/corpus/tool_params/seed1.json
printf '%s' '{"currency":"btc","chain":"bitcoin","amount":"0.1","address":"bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq"}' > fuzz/corpus/tool_params/seed2.json
printf '%s' '{"code":"MXUKMKTR111HI2U1JMAP"}' > fuzz/corpus/tool_params/seed3.json
printf '%s' '{}' > fuzz/corpus/tool_params/seed4.json

# --- ws_cache seeds (JSON) ---
printf '%s' '{"newpair.ticker":{"low":"100","high":"200","last":"150","rlast":"150","at":123,"open":"140","base_volume":"10","quote_volume":"1500","sell":"151","buy":"149","price_change_percent":"5","market_cap":1000000}}' > fuzz/corpus/ws_cache/seed1.json
printf '%s' '{"ext_markets.trades":{"trades":[{"tid":1,"market":"btcusd","type":"buy","date":123,"amount":"0.1","price":"50000","volume":"5000","ask":"50001","bid":"49999"}]}}' > fuzz/corpus/ws_cache/seed2.json

# --- stream_name seeds (valid + adversarial) ---
printf '%s' 'btcusd' >            fuzz/corpus/stream_name/seed1.txt
printf '%s' 'btcusdt-kline-1m' >  fuzz/corpus/stream_name/seed2.txt
printf '%s' 'ext_markets' >       fuzz/corpus/stream_name/seed3.txt
printf '%s' '../etc/passwd' >     fuzz/corpus/stream_name/seed4.txt
printf '%s' 'wss://evil&stream=x' > fuzz/corpus/stream_name/seed5.txt

echo 'Seed corpus created successfully for all 9 targets.'
