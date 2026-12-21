//! Purpose:
//! Regression for hash flooding: string keys crafted to collide under the pre-seed fixed hash
//! must no longer share a bucket chain, because the hash is keyed with a per-process secret.
//!
//! Called from:
//! - `cargo test --test codegen_tests_data` through the arrays test module.
//!
//! Key details:
//! - The test re-implements the OLD fixed-seed string hash to precompute colliding keys, then
//!   compares the time to insert them with the time to insert ordinary keys of the same count.

use crate::support::*;

/// The pre-seed `__rt_hash_bytes` (fixed seed 0x243F6A8885A308D3), as an attacker would model it.
fn fixed_seed_hash(bytes: &[u8]) -> u64 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h: u64 = 0x243F_6A88_85A3_08D3 ^ bytes.len() as u64;
    h = h.wrapping_mul(K);
    let mut rest = bytes;
    while rest.len() >= 8 {
        h ^= u64::from_le_bytes(rest[..8].try_into().unwrap());
        h = h.wrapping_mul(K);
        h ^= h >> 29;
        rest = &rest[8..];
    }
    if rest.len() >= 4 {
        h ^= u64::from(u32::from_le_bytes(rest[..4].try_into().unwrap()));
        h = h.wrapping_mul(K);
        rest = &rest[4..];
    }
    if rest.len() >= 2 {
        h ^= u64::from(u16::from_le_bytes(rest[..2].try_into().unwrap()));
        h = h.wrapping_mul(K);
        rest = &rest[2..];
    }
    if let Some(&byte) = rest.first() {
        h ^= u64::from(byte);
        h = h.wrapping_mul(K);
    }
    h ^= h >> 32;
    h = h.wrapping_mul(K);
    h ^ (h >> 29)
}

/// Keys that share their low 14 hash bits under the fixed seed insert in about the same time as
/// ordinary keys once the seed is per process (before, every insert walked the whole chain).
#[test]
fn test_string_key_hash_is_seeded_per_process() {
    let wanted = fixed_seed_hash(b"k0") & 0x3fff;
    let mut keys = Vec::new();
    let mut i = 0u64;
    while keys.len() < 6000 {
        let key = format!("k{i}");
        if fixed_seed_hash(key.as_bytes()) & 0x3fff == wanted {
            keys.push(key);
        }
        i += 1;
    }
    let source = format!(
        r#"<?php
$evil = explode(' ', '{}');
$t = microtime(true);
$a = [];
foreach ($evil as $k) {{ $a[$k] = 1; }}
$evil_time = microtime(true) - $t;
$t = microtime(true);
$b = [];
for ($i = 0; $i < 6000; $i++) {{ $b['c' . $i] = 1; }}
$control = microtime(true) - $t;
echo count($a), ' ', count($b), ' ', ($evil_time < $control * 8 + 0.01 ? 'ok' : "slow $evil_time $control");
"#,
        keys.join(" ")
    );
    let out = compile_and_run(&source);
    assert_eq!(out, "6000 6000 ok");
}
