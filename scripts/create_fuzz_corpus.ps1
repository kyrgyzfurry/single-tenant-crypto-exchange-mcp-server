# Create seed corpus directories for all fuzz targets.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/create_fuzz_corpus.ps1

$targets = @(
    'validators',
    'url_encode',
    'ws_parse',
    'prompt_args',
    'path_traversal',
    'masking',
    'tool_params',
    'ws_cache',
    'stream_name'
)

foreach ($t in $targets) {
    $dir = "fuzz/corpus/$t"
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
}

# --- validators seeds (plain strings) ---
$validatorSeeds = @{
    'seed1' = 'btcusd'
    'seed2' = 'BTC'
    'seed3' = ''
    'seed4' = 'a'
    'seed5' = '1.5'
    'seed6' = '-5'
    'seed7' = '42'
    'seed8' = 'bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq'
}
foreach ($kv in $validatorSeeds.GetEnumerator()) {
    [System.IO.File]::WriteAllText("fuzz/corpus/validators/$($kv.Key).txt", $kv.Value)
}

# --- url_encode seeds ---
$urlSeeds = @{
    'seed1' = 'hello'
    'seed2' = 'a&b'
    'seed3' = '100%'
    'seed4' = 'key=val'
    'seed5' = "symbol`nbtcusd`nlimit`n100"
    'seed6' = "a&b=c`n100%`nkey#val`nü"
    'seed7' = 'symbol=1&limit=2'
}
foreach ($kv in $urlSeeds.GetEnumerator()) {
    [System.IO.File]::WriteAllText("fuzz/corpus/url_encode/$($kv.Key).txt", $kv.Value)
}

# --- ws_parse seeds (JSON) ---
$wsTicker = '{"btcusd.ticker":{"low":"100","high":"200","last":"150","rlast":"150","at":123,"open":"140","base_volume":"10","quote_volume":"1500","sell":"151","buy":"149","price_change_percent":"5","market_cap":1000000}}'
[System.IO.File]::WriteAllText('fuzz/corpus/ws_parse/seed1.json', $wsTicker)
[System.IO.File]::WriteAllText('fuzz/corpus/ws_parse/seed2.json', '{"ext_markets.trades":{"trades":[]}}')
[System.IO.File]::WriteAllText('fuzz/corpus/ws_parse/seed3.json', '{"btcusdt.orderbook":{"ask":[{"price":"100","volume":"1","amount":"100","factor":"1"}],"bid":[]}}')

# --- prompt_args seeds (JSON) ---
[System.IO.File]::WriteAllText('fuzz/corpus/prompt_args/seed1.json', '{"symbol":"btcusd"}')
[System.IO.File]::WriteAllText('fuzz/corpus/prompt_args/seed2.json', '{"currency":"btc","amount":"0.1","address":"bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq"}')

# --- path_traversal seeds ---
$pathSeeds = @{
    'seed1' = '../../etc/passwd'
    'seed2' = '%2e%2e%2f'
    'seed3' = 'system://status'
    'seed4' = 'tokenspot://market/btcusd'
}
foreach ($kv in $pathSeeds.GetEnumerator()) {
    [System.IO.File]::WriteAllText("fuzz/corpus/path_traversal/$($kv.Key).txt", $kv.Value)
}

# --- masking seeds ---
$maskSeeds = @{
    'seed1' = 'bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq'
    'seed2' = '0x71C7656EC7ab88b098defB751B7401B5f6d8976F'
    'seed3' = 'MXUKMKTR111HI2U1JMAP'
    'seed4' = '12345'
    'seed5' = ''
}
foreach ($kv in $maskSeeds.GetEnumerator()) {
    [System.IO.File]::WriteAllText("fuzz/corpus/masking/$($kv.Key).txt", $kv.Value)
}

# --- tool_params seeds (JSON) ---
[System.IO.File]::WriteAllText('fuzz/corpus/tool_params/seed1.json', '{"symbol":"btcusd","side":"buy","volume":"0.1","type":"limit","volume_unit":"base","price":"50000"}')
[System.IO.File]::WriteAllText('fuzz/corpus/tool_params/seed2.json', '{"currency":"btc","chain":"bitcoin","amount":"0.1","address":"bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq"}')
[System.IO.File]::WriteAllText('fuzz/corpus/tool_params/seed3.json', '{"code":"MXUKMKTR111HI2U1JMAP"}')
[System.IO.File]::WriteAllText('fuzz/corpus/tool_params/seed4.json', '{}')

# --- ws_cache seeds (JSON) ---
[System.IO.File]::WriteAllText('fuzz/corpus/ws_cache/seed1.json', $wsTicker.Replace('btcusd', 'newpair'))
[System.IO.File]::WriteAllText('fuzz/corpus/ws_cache/seed2.json', '{"ext_markets.trades":{"trades":[{"tid":1,"market":"btcusd","type":"buy","date":123,"amount":"0.1","price":"50000","volume":"5000","ask":"50001","bid":"49999"}]}}')

# --- stream_name seeds (valid + adversarial) ---
$streamSeeds = @{
    'seed1' = 'btcusd'
    'seed2' = 'btcusdt-kline-1m'
    'seed3' = 'ext_markets'
    'seed4' = '../etc/passwd'
    'seed5' = 'wss://evil&stream=x'
}
foreach ($kv in $streamSeeds.GetEnumerator()) {
    [System.IO.File]::WriteAllText("fuzz/corpus/stream_name/$($kv.Key).txt", $kv.Value)
}

Write-Host 'Seed corpus created successfully for all 9 targets.'
