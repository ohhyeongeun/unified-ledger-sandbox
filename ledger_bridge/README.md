# Ledger Bridge · 통합원장과 AI 도구 연결

가상의 수입업체가 보낸 지급 요청을 실시간 입력과 일괄 파일로 받아 기존 통합원장으로 결제한다. 같은 요청이 두 채널에 도착해도 한 번만 결제한다. 운영자는 원장과 SQLite의 금액이 일치하는지 AI 클라이언트에서 확인할 수 있다. 금융기관과 무관한 교육용 프로젝트다.

## 재현

저장소 루트에서 Python 3.10 이상으로 실행한다. 추가 설치는 없다.

```sh
python -m unified_ledger
python -m ledger_bridge demo
python -m unittest tests.test_ledger_bridge -v
```

데모는 먼저 A1을 처리하고 같은 ID가 포함된 [9행 파일](demo.jsonl)을 불러온다. 매번 빈 메모리 DB에서 시작한다.

| 입력 10건의 처리 결과 | 건수 | 근거 |
|---|---:|---|
| 결제 | 5 | A1과 B2~B5 |
| 중복 | 1 | A1의 기존 거래번호 반환 |
| 원장 거절 | 2 | B6 고객 확인 미완료, B7 제재 대상 |
| 입력 오류 | 2 | A1 금액 충돌, B8 음수 |

송금인 예금 감소 291,000 최소단위(2,910.00 LUMA)와 수취인 예금 증가 431,262 NIMB를 별도로 대사한다. 원장의 토큰 보존 검사, 거래번호·해시 비교, 로그 검증을 실행한다. 정상 결과는 `reconciled=true`다. 결제 5건 이상일 때 중앙값보다 6 × max(1, 중앙절대편차) 이상 차이가 나는 상단 값 중 경계를 초과한 건을 센다. B5 한 건이 해당한다. 통계적 검토 표시이며 지급을 막지 않는다.

## 채널과 데이터 계약

```sh
python -m ledger_bridge stream --db bridge.sqlite3
```

표준 입력에 아래와 같은 JSON을 한 줄씩 넣으면 즉시 응답한다. 입력을 닫으면 최종 집계를 출력한다.

```json
{"id":"A1","recipient":"exporter","minor":10000}
```

- id는 영문, 숫자, 밑줄, 하이픈으로 된 1~48자 요청 키다. 같은 키와 내용은 최초 결제 또는 거절 결과를 재사용한다.
- recipient는 exporter, pending, blocked 중 하나다. 송금인은 Firefly로 고정한다.
- minor는 1~10¹² 범위의 정수다. 100은 1 LUMA다. 추가 필드는 허용하지 않는다.

```sh
python -m ledger_bridge batch --file ledger_bridge/demo.jsonl --db bridge.sqlite3
python -m ledger_bridge mcp --db bridge.sqlite3
```

배치는 행마다 독립적으로 커밋한다. 오류는 원문 대신 사유를 저장하며 재입력 시 오류 횟수가 누적된다. SQLite에 정상화된 요청과 원장 결과를 기록한다. 재시작과 저장 실패 시 기존 가상 세계부터 순서대로 재실행하며 결과가 달라지면 중단한다.

## AI 조회

MCP 클라이언트의 작업 폴더를 저장소 루트로 지정한다. 아래 경로를 실제 DB 절대 경로로 바꾼다.

```json
{"mcpServers":{"ledger":{"command":"python","args":["-m","ledger_bridge","mcp","--db","/absolute/path/bridge.sqlite3"]}}}
```

stdio 방식의 최소 MCP 서버(2025-06-18)다. 인자가 없는 ledger_summary만 제공한다. 매 호출 시 읽기 전용 DB 복사본을 메모리에서 재생한다. 원본 요청, 거래번호, 결제 기능은 노출하지 않는다. 예시 질문은 “원장 대사가 일치하는지 확인하고 거절과 입력 오류를 구분해 알려줘”다.

한 개의 입력 프로세스와 별도 조회 프로세스를 가정한다. 재생 비용은 이력에 비례한다. 가상 세계와 환율이 달라지면 새 DB를 사용한다. 외부 LLM, 은행망, 실계좌는 연결하지 않는다. DB에는 가상 데이터만 넣고 커밋하지 않는다.
