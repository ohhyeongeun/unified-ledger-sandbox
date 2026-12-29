# 통합 원장 샌드박스 (Unified Ledger Sandbox)

[English](README.en.md)

> **비공식 교육용 시뮬레이션입니다.** BIS(국제결제은행)의 Project Agorá 공개 자료에서 영감을 받아 만들었지만,
> BIS·IIF·어느 중앙은행과도 관계가 없고, 그들의 승인을 받거나 그들의 코드를 쓴 것이 아닙니다.
> 나오는 나라·통화·은행·기업은 모두 지어낸 것이고, 실제 블록체인이나 실제 돈은 전혀 쓰지 않습니다.

여러 나라의 **중앙은행 지급준비금(지준)**과 **상업은행 예금**을 토큰으로 바꿔 **하나의 원장**에 올려 두면,
국경 간 지급이 어떻게 한 번에(원자적으로) 결제될 수 있는지 직접 돌려 볼 수 있는 파이썬 모형입니다.
외부 라이브러리 없이 표준 라이브러리만 씁니다.

## AI 도구 연계 실습

[Ledger Bridge v1.0 실행 가이드](stack/README.md)에서 FastAPI·PostgreSQL·Redis·Kafka·MinIO·Qdrant·Ollama·Grafana 연동과 Docker Compose 검증을 실행할 수 있습니다. 아래 기본 데모는 추가 패키지 없이 실행됩니다.

[Ledger Bridge](ledger_bridge/README.md)에서 실시간 입력과 배치 파일을 같은 원장에 연결하고, SQLite 대사 결과를 읽기 전용 MCP 도구로 조회할 수 있습니다. `python -m ledger_bridge demo`로 실행하세요.

## 배경

- 신현송 현 한국은행 총재는 BIS 경제보좌관 겸 조사국장이던 2023년 6월 연설 「A blueprint for the future monetary system」에서,
  토큰화된 중앙은행 화폐와 예금, 기타 자산을 한 장부에 담는 **통합 원장(unified ledger)**을 제안했습니다.
  요지는 토큰화의 장점을 살리되 **화폐의 단일성(singleness of money)**과 지금의 **이층 구조**(중앙은행–상업은행)를 지키자는 것입니다.
- **Project Agorá**는 이 구상을 국경 간 도매 지급에 시험하는 BIS 혁신허브와 IIF의 민관 협력 프로젝트입니다.
  공개 자료에 따르면 토큰화 예금과 토큰화 중앙은행 지준을 한 공유 플랫폼에 올리고, 여러 통화를 원자적으로 결제하며,
  스마트 계약으로 업무 흐름·컴플라이언스·조건부 지급을 거래 안에 넣습니다. 시제품은 엔드투엔드(E2E) 지급과
  PvP(payment versus payment) 거래를 다뤘고, 2026년 5월 27일 보고서가 나왔습니다.

이 저장소는 위의 **공개된 설명만** 보고 개념을 직접 구현해 본 것입니다. 실제 Agorá 시제품의 설계나 코드와는 다릅니다.

## 개념과 코드의 대응

| 개념 | 이 저장소에서 |
|---|---|
| 통합 원장 | `UnifiedLedger` — 모든 통화의 모든 토큰을 한 장부에 기록 |
| 토큰화 중앙은행 지준 | `AssetKind.RESERVE` — 그 중앙은행에 계좌가 있는 은행만 보유 |
| 토큰화 예금 | `AssetKind.DEPOSIT` — 발행 은행의 고객만 보유, 은행의 부채 |
| 이층 구조 | 중앙은행은 지준만, 은행은 예금만 발행. 고객은 지준을 가질 수 없음 |
| 원자적 결제 | 거래의 모든 단계를 먼저 검사하고, 전부 통과해야 한꺼번에 반영 |
| 국경 간 E2E 지급 | `plan_cross_border_payment` — 예금 소각 → 지준 이동 → (환전) → 지준 이동 → 예금 발행 |
| 매개 통화 | `QuoteBook.route` — 직거래 호가가 없으면 제3 통화(ORRA)를 거침 |
| PvP 외환 | `plan_pvp` — 두 통화 지준을 동시에 맞교환 |
| 사전 검증·컴플라이언스 | `Compliance` — KYC, 제재 명단, 고액 지급 목적 기재를 결제 전에 한 번 검사 |
| 프로그래머빌리티 | `ConditionalPayment` — 자금을 잠갔다가 확인자가 사건을 확인하면 결제, 기한이 지나면 해제 |
| 24시간 결제 | 원장에 마감 시간이 없음(시연은 일요일 밤에 결제) |
| 감사 추적 | 해시로 이어진 거래 기록 `verify_log()` — 과거 기록을 고치면 검증 실패 |
| 데이터 분리 | `view_for()` — 각 참가자는 자기 단계만, 중앙은행은 자기 통화 단계를 봄 |

## 가상 세계

| 나라 | 통화 | 중앙은행 | 은행 |
|---|---|---|---|
| 루마리아 Lumaria | LUMA (Lumen, 소수 2자리) | Central Bank of Lumaria | Lantern Bank |
| 님바라 Nimbara | NIMB (Nimbo, 소수 없음) | Central Bank of Nimbara | Kestrel Bank |
| 오레니아 Orrenia | ORRA (Orren, 매개 통화) | Central Bank of Orrenia | Vaultline Bank |

Polaris Bridge Bank는 세 통화 모두에 지준 계좌가 있는 환거래(코레스) 은행입니다.
통화 코드는 일부러 네 글자로 지어, 세 글자인 실제 ISO 4217 통화 코드와 절대 겹치지 않게 했습니다.

## 실행

파이썬 3.10 이상이면 됩니다. 설치할 것은 없습니다.

```bash
python -m unified_ledger            # 한국어 시연
python -m unified_ledger --lang en  # 영어 시연
python examples/quickstart.py       # 가장 짧은 사용 예
python -m unittest discover -s tests -t .
```

시연은 일곱 장면으로 이루어집니다.

1. 가상 세계와 은행 대차대조표
2. 원자적 국경 간 지급 (LUMA → NIMB)
3. 매개 통화(ORRA)를 거치는 지급
4. PvP 외환 거래
5. 사전 검증: KYC 미완료·제재 대상에게 보내면 아무것도 움직이지 않음.
   같은 지급을 **기존 방식처럼 단계별로** 처리하면 3단계에서 멈춰 돈이 중간에 묶이는 모습과 비교
6. 조건부 결제: 배송 확인 시 결제, 기한 경과 시 자동 해제
7. 해시 체인 검증, 참가자별 보기, 통화 보존 검사

## 구조

```
unified_ledger/
  model.py        통화·참가자·토큰 종류
  ledger.py       통합 원장: 단계(mint/burn/transfer), 원자적 실행, 잠금, 해시 기록, 보기
  compliance.py   KYC·제재·고액 지급 규칙
  crossborder.py  호가·경로 찾기·환전·국경 간 지급·PvP
  contracts.py    조건부 결제(프로그래머블 지급)
  legacy.py       비교용 단계별 결제 모형
  world.py        가상 세계 설정
  demo.py         시연
tests/            단위 테스트
examples/         짧은 사용 예
```

## 이 모형이 하지 않는 것

- 실제 블록체인·분산 원장·암호 서명이 아닙니다. 한 프로세스 안의 파이썬 객체이고, `authorized_by`는 서명을 흉내 낸 것입니다.
- 은행 예금은 대출로 생긴다고 단순화했고, 담보·이자·유동성 규제·결제 완결성의 법적 문제는 다루지 않습니다.
- 환율은 고정 호가이고, 시장·유동성 공급은 없습니다.
- 데이터 분리는 보여 주기 방식일 뿐 암호학적 비밀 보장이 아닙니다.
- 공개된 Agorá 관련 해설에 따르면 실제 시제품도 처리량·장애 대응·기존 RTGS 연동 등은 아직 검증 범위 밖이었습니다. 이 모형은 그보다 훨씬 단순합니다.

## 참고한 공개 자료

- BIS, [Project Agorá 프로젝트 페이지](https://www.bis.org/about/bisih/topics/fmis/agora.htm)
- BIS, [Project Agorá: a shared programmable platform for wholesale cross-border payments](https://www.bis.org/publ/othp110.htm) (2026-05-27)
- BIS, [Project Agorá FAQ](https://www.bis.org/innovation_hub/projects/agora_faq.pdf)
- Hyun Song Shin, [A blueprint for the future monetary system](https://www.bis.org/speeches/sp230625b.htm) (2023-06-25)

## 라이선스

[MIT](LICENSE)
