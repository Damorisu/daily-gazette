# 작업 기록

## 2026-11-29

### 계획
- 처음 계획(EPUB을 만들어 이북 리더기로 발송)을 세웠다가, 사용자 요청으로 방향을 바꿨다. 지금 계획은 LLM 없이 알고리즘으로 순위를 매기는 iPhone 앱(Rust 코어 + SwiftUI)이다(PLAN.md).
- 조사(agy): 소스 API 주소, arXiv 이용 규정, Rust iOS 타깃 지원 등급, 무료 서명 기간. 검토(codex): 두 차례, 판단이 필요한 항목은 PLAN.md에 결정으로 반영했다.

### 0단계: 저장소와 도구
- Cargo 워크스페이스(`core`, `cli`), AGENTS.md, CI(GitHub Actions: fmt·clippy·test, iOS 타깃 빌드), PR·이슈 템플릿, Dependabot.
- 확인: 로컬 `cargo build`·`cargo test`·`cargo fmt --check`·`cargo clippy -D warnings` 통과.
- 남은 일: 이 Mac에는 Xcode와 rustup이 없어 iOS 타깃 빌드는 CI의 macOS 러너에서만 확인한다.

## 2026-11-30

### 1단계: 수집 (#1)
- 코어: JSON·XML·HTML·URL·날짜 처리를 직접 구현했다. 외부 크레이트 없이 RSS 2.0·RSS 1.0·Atom을 읽는다(PLAN.md 7장, `quick-xml` 제외).
- 소스: arXiv RSS(개정 공고 제외), Hugging Face Daily Papers·트렌딩 모델·스페이스, Hacker News(Algolia), 일반 피드(GeekNews, HF 블로그).
- 같은 arXiv 논문은 소스가 달라도 한 항목으로 합치고 신호를 모은다. 90일이 지난 글은 저장하지 않는다.
- 저장: `items.jsonl`, `state.json`, `config.json`(없으면 기본값으로 만든다). ETag·Last-Modified로 조건부 요청을 한다.
- CLI: `gazette-cli fetch|list|sources`. 받기는 macOS의 `curl`을 부른다.
- 사용자 요청으로 주석을 모두 없앴고 AGENTS.md에 규칙으로 넣었다.
- 검토(#9): 날짜의 UTF-8 경계 panic, XML 중첩 제한, JSON 무한대 숫자, IPv6 포트 분리, 같은 주 소스의 메타데이터 갱신, 시각 차이 오버플로를 고쳤다. 저장 임시 파일을 배타 생성하고 curl의 옵션 주입·설정 파일·프로토콜·임시 경로를 제한했다. PLAN.md의 C 주석과 Cargo.lock의 생성 주석을 지웠다.
- 확인: 단위 테스트 41개, 고정 샘플 통합 테스트 14개 통과, clippy·fmt 통과. 실제 받기에서 7개 소스 중 6개가 항목을 주고(arXiv는 주말이라 0개) 230개를 저장했다.
- 남은 일: arXiv 샘플은 주말이라 손으로 만들었다(`arxiv_rss_handmade.xml`). 평일에 실제 응답으로 바꾼다.

### CI: checkout 갱신 (#10, PR #5)
- actions/checkout을 v5에서 v7로 올렸다.
- 확인: PR diff가 두 작업의 Actions 버전 변경뿐임을 검토했다. 변경 전 두 CI 검사가 통과했다. main 반영과 작업 기록 추가 뒤 두 검사를 다시 확인한다.
- 남은 일: 없다.

### 2단계: 텍스트 알고리즘 (#2)
- `core/src/text/`: 토큰화(영어 어간·대문자 약어 복수형·이름 조각, 한국어 조사 떼기·음절 2-gram), TF-IDF(코사인), BM25(k1=1.2, b=0.75), MinHash·LSH(64해시, 16밴드×4행, Jaccard 0.6 재검증, union-find), TextRank(d=0.85, 약어·소수점을 피하는 문장 나누기), 태그(df≥2, 제목 단어 2배).
- `Analysis::build(items)`가 위를 한 번에 만든다. CLI에 `search`, `dupes`, `show`를 더하고 `list`에 태그를 보인다.
- 실제 데이터로 보며 고친 것: `GPUs`가 `gpus`로 남던 문제(대문자 약어 복수형), `Inkling`으로 `Inkling-2-Mini`를 못 찾던 문제(이름 조각), 같은 회사의 다른 모델이 한 묶음이 되던 문제(모델·스페이스는 저장소 이름만 비교), 본문의 일반 단어가 태그가 되던 문제(제목 단어 가중).
- 검토(PR #11): 같은 긴 제목은 대표 하나만 LSH에 넣고, 핵심 문장 0개 요청을 처리했다. 통합 테스트 임시 경로를 분리하고 빈 입력·붙어 있는 한영·UTF-8 경계 회귀 테스트를 더했다. 서로 다른 제목이 같은 LSH 버킷에 몰리면 후보 비교는 최악 O(n²)이고, TextRank는 한 본문의 문장 수에 대해 O(s²)이다.
- 확인: 단위 테스트 60개, 통합 테스트 17개(고정 샘플에서 같은 논문이 다른 URL로 와도 한 묶음, 검색 순서, 태그·핵심 문장), CLI 테스트 2개 통과. clippy·fmt 통과.
- 남은 일: 검색은 BM25만 쓰므로 같은 이름의 파생 모델이 원본보다 위에 올 수 있다. 3단계에서 인기 신호와 합친다.

### 3단계: 순위 (#3)
- `core/src/rank/`: 인기 백분위(소스별 대표 신호, 최근 7일, 평균 순위 동률, 표본 5개 미만은 0.5, 여러 소스면 최댓값), 신선도(종류별 τ), 키워드 관심도(BM25, 맞으면 0.5 이상), 합성 점수, MMR(λ=0.7)과 구간별 상한(소스 5, 갈래 4), 같은 소식은 한 장.
- 항목에 `last_seen`을 더했다(옛 파일은 `first_seen`으로 채운다). 모델·스페이스는 최근 2일 안에 트렌딩 목록에 있던 것만 후보가 된다.
- CLI `rank`(`--explain`, `--kind`, `--keywords`, `--weights`, `--lambda`).
- 실제 데이터로 보며 고친 것: 첫 받기 직후 모델·스페이스가 상위 10개를 모두 차지했다. 신선도를 저장소를 만든 시각으로 재고(τ 14일), 갈래 상한 4를 더해 상위 10개가 모델·스페이스 4, 뉴스 4, 논문 1, 글 1로 섞였다.
- 확인: 단위 테스트 70개, 통합 테스트 20개(구간마다 소스 5개 이하, 같은 소식 중복 없음, 키워드가 맞는 항목을 끌어올림, 탭 필터), CLI 테스트 2개 통과. clippy·fmt 통과.
- 남은 일: 키워드가 비어 있어 관심도는 아직 모두 0.5다. 5단계에서 행동 학습으로 바꾼다. 4단계(iOS)에는 Xcode와 rustup이 필요하다.
