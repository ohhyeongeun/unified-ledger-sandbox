# Unified Ledger Sandbox (Rust CLI)

High-performance Rust port of [unified-ledger-sandbox](../README.en.md), providing full algorithmic and CLI parity with the Python simulation of a multi-currency unified ledger.

## Build & Test

```bash
cargo test
cargo build --release
```

## Usage

```bash
# Run the 7-scene walkthrough demo (Korean default, or --lang en)
unified-ledger
unified-ledger --lang en
unified-ledger demo --lang en

# Run the quickstart cross-border payment example
unified-ledger quickstart
unified-ledger quickstart --json

# Inspect the initial fictional world (currencies, quotes, bank balance sheets)
unified-ledger world
unified-ledger world --json

# Simulate an atomic cross-border payment
unified-ledger pay --amount 120000 --send LUMA --receive NIMB --memo "invoice LM-0042"
unified-ledger pay --amount 1500000 --purpose "machinery import" --json

# Simulate an atomic PvP FX swap
unified-ledger pvp --amount-a 200000 --currency-a ORRA --amount-b 32280000 --currency-b NIMB
```

## Modules

- `model`: currencies (4-letter codes, minor-unit arithmetic), participants, roles, tokenised assets
- `ledger`: `UnifiedLedger`, atomic multi-leg execution, holds, SHA-256 hash-chained audit log, per-party redacted views, conservation invariants
- `compliance`: pre-settlement KYC, sanctions, and large-value purpose rules
- `crossborder`: `QuoteBook`, BFS vehicle-currency routing, exact decimal FX conversion (round-down), E2E payment planner, PvP FX
- `contracts`: `EventBoard` and programmable `ConditionalPayment` (lock / confirm / deadline refund / cancel)
- `legacy`: sequential step-by-step correspondent model for comparison
- `world`: fictional 3-country / 3-currency setup (`LUMA`, `NIMB`, `ORRA`)
- `demo`: 7-scene Korean & English walkthrough
