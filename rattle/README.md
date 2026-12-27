# Rattle Formal Verification Pilot (`unified-ledger-sandbox`)

> **Disclaimer:** The `.rt` and `.antt` files in this directory are **uncompiled experimental stubs** following `anthropics/rattle` research-preview contract syntax. Because the Rattle compiler/prover (`anthropics/rattle`) is an unmaintained x86-64 Linux research preview requiring ~32 GiB RAM and 4–6 hours to bootstrap, mechanical compilation and proof checking have not been executed here. For production/runtime speed, use the zero-dependency Rust engine in `../rust/`.

## Why Unified Ledger is a Primary Rattle Target

A multi-currency unified ledger has strict, discrete integer invariants where a single arithmetic bug or partial settlement can create or destroy money:

1. **Exact Conservation of Money (`atomic_transfer`)**: `from_after + to_after == from_bal + to_bal` with no underflow/overflow and strict hold respect (`from_after >= held`).
2. **Supply Conservation (`atomic_mint`, `atomic_burn`)**: Total token supply tracks exact integer deltas without floating-point rounding drift.
3. **Atomic PvP Conservation (`pvp_swap`)**: Simultaneous two-currency reserve exchange succeeds all-or-nothing, conserving both currencies independently.
4. **Two-Tier Architecture & Singleness (`two_tier_eligible`)**: Customers can never hold central bank reserves; only member commercial banks with reserve access may hold reserves; only a bank's own customers may hold its deposit tokens.
5. **Hold Safety (`place_hold`, `available_balance`)**: Locked funds can never exceed total balance, blocking double-spending prior to conditional settlement.

## Files

- `src/lib.rt`: `#[total]`, `#[never_panics]` kernel functions with `requires` / `ensures` contracts.
- `specs/Ledger.antt`: Discrete invariant specification stubs for AnTT.
- `proofs/Ledger.antt`: Proof obligation skeletons for conservation and two-tier eligibility.
