use criterion::{Criterion, criterion_group, criterion_main};
use single_tenant_crypto_exchange_mcp_server::build_signature;
use std::hint::black_box;

const TEST_SECRET: &str = "0123456789abcdef0123456789abcdef";

fn bench_hmac_sign(c: &mut Criterion) {
    c.bench_function("hmac_sign_empty_payload", |b| {
        b.iter(|| {
            build_signature(
                black_box(TEST_SECRET),
                black_box("1723464672584"),
                black_box("test-key-uid"),
                black_box("100000"),
                black_box(""),
            )
            .unwrap()
        })
    });

    c.bench_function("hmac_sign_typical_payload", |b| {
        b.iter(|| {
            build_signature(
                black_box(TEST_SECRET),
                black_box("1723464672584"),
                black_box("test-key-uid"),
                black_box("100000"),
                black_box("symbol=btcusdt&side=buy&volume=1.0&price=50000.0&type=limit"),
            )
            .unwrap()
        })
    });
}

criterion_group!(benches, bench_hmac_sign);
criterion_main!(benches);
