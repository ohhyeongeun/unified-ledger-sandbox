# Ledger Bridge 1.0

가상 국경 간 결제가 입력 채널에서 원장, 분석 저장소, AI 조회 도구까지 전달되는 과정을 재현한다. 기존 `unified_ledger`가 모든 결제를 검증하고 실행한다. 실계좌, 실고객 정보, 운영망을 사용하지 않는다.

## 실행

저장소 루트에서 Python 3.12, Docker Compose v2와 Bash를 사용한다. 여러 이미지와 Qwen 가중치를 내려받으므로 첫 실행 시 네트워크와 디스크 공간이 필요하다.

```bash
python -m venv .venv
source .venv/bin/activate
python -m pip install -r stack/requirements.txt
python -m unittest discover -s tests -t . -v
python -m unittest stack.check -v
bash stack/verify.sh
```

검증 스크립트는 임시 Compose 프로젝트를 만들고 종료 시 해당 프로젝트의 볼륨만 삭제한다. 18080, 19090, 13000 포트를 비운 상태에서 실행한다.

### 대화형 실습

```bash
export LAB_PASS=$(openssl rand -hex 16)
docker compose -f stack/compose.yml build api
docker compose -f stack/compose.yml pull minio || docker build -f stack/Minio.Dockerfile -t quay.io/minio/minio:RELEASE.2025-04-22T22-12-26Z stack
docker compose -f stack/compose.yml up -d
docker compose -f stack/compose.yml exec ollama ollama pull qwen2.5:0.5b
url=http://127.0.0.1:18080
curl -fsS -H 'Content-Type: application/json' -d '{"id":"order1","recipient":"exporter","minor":10000}' "$url/payments"
curl -fsS -X POST "$url/sync"
curl -fsS "$url/cache"
curl -fsS -X POST "$url/export"
curl -fsS -H 'Content-Type: application/json' -d '{"question":"reconciliation: how many payments settled?"}' "$url/analyze"
```

- [API 문서](http://127.0.0.1:18080/docs)에서 직접 요청할 수 있다. 실습용으로 인증 없이 로컬에만 포트를 바인딩한다.
- [Grafana](http://127.0.0.1:13000/d/ledgerbridge) 계정은 admin, 암호는 첫 실행 때 정한 LAB_PASS다. [Prometheus](http://127.0.0.1:19090)에서 bridge_reconciled를 조회한다.
- 종료할 때 `docker compose -f stack/compose.yml down`을 사용한다. 같은 볼륨으로 다시 실행할 때는 초기 LAB_PASS를 유지한다. 자격 정보와 DB는 Git에 올리지 않는다.

## 단계별 계약

| 버전 | 동작과 검증 지점 |
|---|---|
| 0.2 | POST /payments, GET /summary. 동일 키 재시도는 최초 결과를 반환한다. 내용이 다르면 409, 형식 오류는 422다. |
| 0.3 | POST /sync가 SQLite와 PostgreSQL 전체 행을 비교하고 Redis에 60초간 결과를 캐시한다. GET /cache는 마지막 동기화 기준이다. |
| 0.4 | 동기화한 행을 worker가 Kafka bridge.v1으로 발행한다. 수신자는 PostgreSQL audit에 ID별 한 번 기록 후 오프셋을 커밋한다. |
| 0.5 | POST /export가 Parquet 스냅숏을 MinIO에 저장하고 다시 읽어 테이블을 비교한다. |
| 0.6 | POST /context가 문자 n-gram 벡터로 Qdrant의 한·영 운영 문서 5개 중 2개를 찾는다. |
| 0.7 | POST /analyze가 집계와 검색 결과를 로컬 Ollama의 Qwen2.5 0.5B에 전달한다. 응답에서 원본 수치, 문서와 생성문을 분리한다. |
| 0.8 | POST /channels/{channel}에서 아래의 가상 전문을 처리한다. 세 채널이 결제 키를 공유한다. |
| 0.9 | GET /metrics에서 잔액 대사와 처리 건수를 노출한다. API 재시작 시 SQLite를 재생한다. |
| 1.0 | Compose에서 300건 순차 HTTP 요청, 중복 전송, 재시작, 저장·수신·검색·생성 결과를 확인한다. |

채널 본문은 payload 문자열 한 개를 담은 JSON 객체다. eai는 order1,exporter,10000 형태의 쉼표 구분 문자열, mci는 결제 JSON을 직렬화한 문자열, fep는 요청 키 12자리(우측 공백), 수취인 코드 E/P/B, 금액 12자리(좌측 0)다. 실제 기관 전문과 호환성을 주장하지 않는다.

## 장애 대응과 범위

- API와 원장은 단일 쓰기 프로세스로 실행한다. SQLite가 기준 기록이다. 기존 CLI와 API가 같은 DB에 동시에 쓰지 않도록 한다. API 기본값은 메모리이며 Compose는 /state/bridge.db를 사용한다.
- 외부 저장소 장애 시 먼저 /summary로 결제를 확인한다. 복구 후 /sync를 다시 호출한다. 발행 확인 전에 worker가 종료되면 중복 전달될 수 있다. audit의 기본 키가 중복 저장을 막는다. Kafka는 단일 브로커다.
- 대사 불일치 시 입력을 중단하고 SQLite와 PostgreSQL의 요청 ID, 수취액, 거래 해시를 비교한다. 원본을 보존한 채 가상 세계와 환율 버전을 확인한다. 원장을 초기화하고 기존 파생 DB를 섞지 않는다.
- 검색은 작은 문서 집합에서 어휘가 일치하는 질문에 적합하다. 모델 생성문은 오류가 있을 수 있다. 결제 판단에는 사용하지 않는다.
- 처리량 측정은 단일 클라이언트가 100 LUMA를 300회 순차 결제하는 구간이다. 이미지 준비, /sync 이후 처리, 분석 시간은 제외한다. 전체 시스템의 최대 처리량이나 운영 SLA로 해석하지 않는다.

## 2026-12-29 통합 실행 기록

[검증 로그](https://github.com/ohhyeongeun/unified-ledger-sandbox/actions/runs/52505211044) · [기존 테스트](https://github.com/ohhyeongeun/unified-ledger-sandbox/actions/runs/52505211037) · [실행 코드](https://github.com/ohhyeongeun/unified-ledger-sandbox/commit/5aace56660afc97fea176d3971d6d213e5081754)

| 검증 대상 | 관찰 결과 |
|---|---|
| 원장과 API | Python 3.10 및 3.13에서 각 36개, Rust 5개, 추가 통합 단위 테스트 5개 통과 |
| Docker 단일 클라이언트 | 300건, 초당 248.96건, 중앙값 3.74 ms, p95 6.60 ms |
| 재시작 후 대사 | 30,000 LUMA 송금, 4,446,000 NIMB 수취, 거절 0건, 대사 일치 |
| PostgreSQL, Redis, Kafka | 원장과 투영 테이블 비교 통과, 캐시 응답 일치, 감사 테이블 300건 |
| MinIO | Quay 인증 오류 후 지정한 릴리스 소스 빌드 성공. Parquet 15,147바이트, 300행 재조회 일치 |
| 모니터링 | Prometheus 대사 지표 1, Grafana 패널 6개 등록 |
| Qdrant 및 Ollama | 운영 문서 2개 검색, Qwen2.5 0.5B가 44토큰 생성. 결제 300건 및 거절 0건 응답 확인 |

단일 실행의 관측값이다. 전체 회계 정확성이나 모델의 일반적인 답변 품질은 평가하지 않았다.
