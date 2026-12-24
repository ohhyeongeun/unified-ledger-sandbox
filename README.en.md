# Unified Ledger Sandbox

[한국어](README.md)

> **An unofficial, educational simulation.** It is inspired by the public material on the BIS's Project Agorá,
> but it is not affiliated with, endorsed by or built from the code of the BIS, the IIF or any central bank.
> Every country, currency, bank and firm in it is invented, and it never touches a real blockchain or real money.

A small Python model that puts tokenised **central bank reserves** and tokenised **commercial bank deposits**
in several currencies on **one ledger**, so you can watch a cross-border payment settle in a single atomic step.
It uses only the standard library.

## Background

- In his June 2023 speech "A blueprint for the future monetary system", Hyun Song Shin, then Economic Adviser and
  Head of Research at the BIS and now Governor of the Bank of Korea, proposed a **unified ledger** holding
  tokenised central bank money, tokenised deposits and other tokenised claims, keeping the **singleness of money**
  and the **two-tier system** of central and commercial banks.
- **Project Agorá**, run by the BIS Innovation Hub with the IIF, tests that idea for wholesale cross-border payments.
  By its public description, it puts tokenised deposits and tokenised reserves on a shared platform, settles across
  currencies atomically, and uses smart contracts for workflow, compliance and conditional payments. Its prototype
  covered end-to-end (E2E) payments and payment-versus-payment (PvP); the report came out on 27 May 2026.

This repository implements those concepts from the **public descriptions only**. It is not the Agorá prototype's design or code.

## Concepts and where they live

| Concept | Here |
|---|---|
| Unified ledger | `UnifiedLedger`: one record for every token in every currency |
| Tokenised reserves | `AssetKind.RESERVE`: held only by banks with an account at that central bank |
| Tokenised deposits | `AssetKind.DEPOSIT`: held only by the issuing bank's customers; a liability of that bank |
| Two-tier system | central banks issue reserves, banks issue deposits, customers never hold reserves |
| Atomic settlement | every leg is checked first; all apply together or none does |
| Cross-border E2E payment | `plan_cross_border_payment`: burn deposit → move reserves → (FX) → move reserves → mint deposit |
| Vehicle currency | `QuoteBook.route`: with no direct quote, go through a third currency (ORRA) |
| PvP FX | `plan_pvp`: two banks swap reserves in two currencies at once |
| Pre-validation and compliance | `Compliance`: KYC, a sanctions list and a purpose for large payments, checked once before settlement |
| Programmability | `ConditionalPayment`: lock funds, pay when a confirmer confirms an event, unlock after a deadline |
| Always-on settlement | the ledger has no cut-off times (the demo settles on a Sunday night) |
| Audit trail | hash-chained log; `verify_log()` fails if any past entry is edited |
| Data separation | `view_for()`: each party sees its own legs; a central bank sees legs in its currency |

## The fictional world

| Country | Currency | Central bank | Bank |
|---|---|---|---|
| Lumaria | LUMA (Lumen, 2 decimals) | Central Bank of Lumaria | Lantern Bank |
| Nimbara | NIMB (Nimbo, no decimals) | Central Bank of Nimbara | Kestrel Bank |
| Orrenia | ORRA (Orren, vehicle currency) | Central Bank of Orrenia | Vaultline Bank |

Polaris Bridge Bank is a correspondent with reserve accounts in all three currencies.
Currency codes have four letters on purpose, so they can never match a real three-letter ISO 4217 code.

## Run it

Python 3.10 or newer; nothing to install.

```bash
python -m unified_ledger            # demo in Korean
python -m unified_ledger --lang en  # demo in English
python examples/quickstart.py       # the shortest example
python -m unittest discover -s tests -t .
```

The demo has seven scenes:

1. The fictional world and bank balance sheets
2. An atomic cross-border payment (LUMA → NIMB)
3. A payment routed through a vehicle currency (ORRA)
4. PvP FX
5. Pre-validation: paying an unverified or sanctioned firm moves nothing. The same payment run
   **step by step, like today's correspondent chains**, stops at step 3 with money stranded part-way
6. A conditional payment: pay on confirmed delivery, unlock automatically after the deadline
7. Hash-chain check, per-party views and a conservation check

## Layout

```
unified_ledger/
  model.py        currencies, participants, token kinds
  ledger.py       the unified ledger: legs, atomic execution, holds, hash log, views
  compliance.py   KYC, sanctions and large-value rules
  crossborder.py  quotes, routing, FX, cross-border payments, PvP
  contracts.py    conditional (programmable) payments
  legacy.py       step-by-step model for comparison
  world.py        the fictional setup
  demo.py         the walkthrough
tests/            unit tests
examples/         a short example
```

## What this model does not do

- It is not a blockchain, a distributed ledger or cryptographic signing. It is Python objects in one process; `authorized_by` stands in for signatures.
- Deposits are simply created by lending; collateral, interest, liquidity rules and the legal side of settlement finality are out of scope.
- FX rates are fixed quotes; there is no market or liquidity provision.
- Data separation is a filtered view, not a cryptographic privacy guarantee.
- Public commentary on Agorá notes that even the real prototype left throughput, resilience and links to existing RTGS systems untested; this model is far simpler still.

## Public sources used

- BIS, [Project Agorá project page](https://www.bis.org/about/bisih/topics/fmis/agora.htm)
- BIS, [Project Agorá: a shared programmable platform for wholesale cross-border payments](https://www.bis.org/publ/othp110.htm) (27 May 2026)
- BIS, [Project Agorá FAQ](https://www.bis.org/innovation_hub/projects/agora_faq.pdf)
- Hyun Song Shin, [A blueprint for the future monetary system](https://www.bis.org/speeches/sp230625b.htm) (25 June 2023)

## Licence

[MIT](LICENSE)
