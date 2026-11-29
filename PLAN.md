# Daily Gazette 계획

논문, IT 뉴스, 허깅페이스 소식을 한곳에서 보는 iPhone 앱을 만든다. LLM은 쓰지 않는다. 수집, 중복 묶기, 관심도, 순위는 직접 구현한 알고리즘으로 한다.

- 이전 계획(EPUB을 만들어 이북 리더기로 발송)은 접었다. 필요해지면 7단계에서 "EPUB으로 내보내기"로 다시 판단한다.

## 0. Rust로 iOS 앱을 만들 수 있나

만들 수 있다. 구성은 이렇다.

- Rust 코어를 iOS용 정적 라이브러리로 빌드한다. 실기기는 `aarch64-apple-ios`, Apple Silicon 시뮬레이터는 `aarch64-apple-ios-sim` 타깃이다. 둘 다 Rust 공식 지원 Tier 2라 rustup으로 표준 라이브러리를 받을 수 있다. 각 타깃을 `cargo build --release --target <타깃>`으로 따로 빌드한다. 두 `.a`와 공통 C 헤더를 `xcodebuild -create-xcframework -library <경로> -headers <헤더 폴더>`로 각각 지정해 묶는다. Xcode에 연결하고 bridging header나 module map으로 C 선언을 Swift에 노출한다. iOS 배포 타깃은 앱과 코어 모두 17.0으로 맞춘다.
- 화면은 SwiftUI로 얇게 만든다. iOS 앱의 진입점, 화면, 네트워크, 백그라운드 갱신은 Apple SDK를 거쳐야 해서 Swift가 조금은 필요하다. 수집 계획, 파싱, 알고리즘, 저장은 Rust가 맡는다.
- 화면까지 Rust로 짜는 방법(Slint, Makepad, Dioxus 등)도 있다. 하지만 큰 외부 의존성이고 iOS 지원이 아직 덜 다듬어져 있다. SwiftUI는 시스템 프레임워크라 의존성이 아니다.
- Swift와 Rust 사이는 C ABI로 직접 잇는다. `extern "C"` 함수 몇 개가 JSON 문자열을 주고받는다. UniFFI·cbindgen은 쓰지 않는다.

지금 이 Mac에 없는 것:
- Xcode: Command Line Tools만 있다. iOS 빌드와 시뮬레이터에는 Xcode 앱이 필요하다.
- rustup: Rust가 Homebrew로 설치되어 있다. Homebrew Rust에는 iOS 타깃의 표준 라이브러리가 없으므로 rustup으로 바꾸고 `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`을 한다.

## 1. 구조

```
SwiftUI 앱 ─ 화면, URLSession 받기, 백그라운드 갱신, Safari 뷰
   │  C ABI (JSON 문자열)
Rust 코어 ─ 받을 주소 계획 → 응답 파싱 → 정규화 → 중복 묶기 → 점수 → 순위 → 저장·검색
   │
Mac CLI ─ 같은 코어로 터미널에서 받기·순위 확인·가중치 조정
```

- 네트워크 요청은 Swift의 URLSession이 한다. Rust가 받을 주소 목록을 내주면 Swift가 받아서 응답 바이트를 Rust에 넘긴다. 그래서 Rust 코어에는 HTTP·TLS 의존성이 없다.
- 코어는 "바이트를 받아 데이터를 내놓는" 함수들이라 Mac에서 고정 샘플로 테스트할 수 있다.
- Mac CLI(`gazette-cli`)는 macOS에 들어 있는 `curl`을 하위 프로세스로 불러 받는다. 기본 설정과 URL 글로빙을 끄고 HTTP·HTTPS 요청과 리다이렉트만 허용한다. 응답은 배타 생성한 전용 임시 디렉터리에 받는다. 알고리즘은 앱 없이 터미널에서 다듬는다.
- 글을 열 때는 `SFSafariViewController`를 쓴다. 읽기 모드는 지원하는 페이지에서만 가능하다. 앱 안의 본문 표시에는 별도 추출이 필요 없다. 핵심 문장에는 소스가 제공한 초록·피드 텍스트만 쓴다. 논문은 arXiv 초록 페이지와 PDF로 연결한다.

C ABI(`core/include/gazette.h`, 구현 `core/src/ffi.rs`):

```c
GzCore *gz_open(const char *data_dir);
void    gz_close(GzCore *core);
void    gz_string_free(char *s);
char   *gz_fetch_plan(GzCore *core, int64_t now, bool force);
char   *gz_ingest(GzCore *core, const char *response_json, const uint8_t *body, size_t len, int64_t now);
char   *gz_feed(GzCore *core, const char *query_json, int64_t now);
char   *gz_event(GzCore *core, const char *event_json, int64_t now);
char   *gz_config(GzCore *core);
char   *gz_set_config(GzCore *core, const char *config_json);
```

- `gz_open`은 실패하면 NULL을 돌려준다. 시각(`now`)은 호출하는 쪽이 넘겨 테스트에서 고정할 수 있게 한다.
- 피드 질의: `{tab: today|papers|models|news|saved, search?, tag?, limit?}`(limit 1~200, 기본 50). 뉴스 탭에는 블로그 글도 들어간다. 응답: `{tab, count, items: [카드], trending?: [{term, count, z}]}`. 오늘 탭에서 검색·태그가 없을 때만 떠오르는 키워드를 최대 8개 넣는다. 카드: `{id, kind, title, url, sources, published, signals: [{label, value}], tags, key_sentence, story_size, links, saved, exploration}`.
- 이벤트: `{item_id, action: impression|open|save|unsave|hide|unhide|more|less, at?}`. 응답 `{recorded}`. 노출은 항목마다 하루 한 번만 기록한다.
- 설정: `gz_config`는 `config.json`과 같은 꼴을 돌려주고, `gz_set_config`는 빠진 값을 기본값으로 채워 저장한 뒤 저장된 설정을 돌려준다.
- 안전 계약은 아래 목록이 전부다. 주석 규칙 때문에 코드에는 `# Safety` 문서를 두지 않고 `ffi.rs`에서만 clippy의 `missing_safety_doc`을 끈다.

- 문자열은 모두 NUL로 끝나는 UTF-8이다. 인자로 받은 포인터는 호출하는 동안만 읽고 보관하지 않는다.
- Rust가 돌려준 문자열은 Swift가 소유한다. 고치지 않고 `gz_string_free`로 한 번만 해제한다.
- 실패는 `{"error": "..."}` JSON으로 돌려준다. 경계 함수는 `catch_unwind`로 panic을 잡아 오류로 바꾼다. panic이 Swift로 넘어가지 않는다.
- `GzCore`는 동시에 한 호출만 받는다. 호출마다 스레드가 달라도 된다(Rust 쪽은 `Send`). Swift는 actor 하나로 호출을 줄 세운다. 갱신이 진행 중이면 새 갱신 요청은 무시한다. `gz_close`는 진행 중인 호출과 받기가 모두 끝난 뒤 한 번 부른다.

받기 계약:
- 요청: `{id, url, headers, timeout_ms}`. headers에는 지난번 응답의 `ETag`·`Last-Modified`로 만든 조건부 요청 헤더가 들어간다. 여러 페이지가 필요하면 다음 페이지는 ingest 뒤 다음 `gz_fetch_plan`에서 나온다.
- 응답(`response_json`): `{request_id, status, final_url, headers}`. status 0은 전송 오류·취소이고 그 소스는 다음 회차에 다시 받는다. 304는 변화 없음이다.
- body는 URLSession이 압축을 푼 바이트다. UTF-8만 받는다. 다른 인코딩이면 그 소스를 오류로 기록한다. EUC-KR 소스가 생기면 그때 `encoding_rs`를 판단한다.

## 2. 소스

| 분류 | 소스 | 주소 | 인기 신호 |
|---|---|---|---|
| 논문 | arXiv | `https://rss.arxiv.org/rss/cs.CL+cs.LG` (카테고리를 `+`로 잇는다) | 없음. HF·HN에서 같은 논문을 찾으면 그 신호를 붙인다. |
| 논문 | Hugging Face Daily Papers | `https://huggingface.co/api/daily_papers` (1단계에서 응답 샘플로 확인) | upvotes |
| 모델 | Hugging Face 트렌딩 모델·스페이스 | `https://huggingface.co/api/models?sort=trendingScore`, `/api/spaces?sort=trendingScore` | 트렌딩 점수, likes, downloads |
| 뉴스 | Hacker News | `https://hn.algolia.com/api/v1/search?tags=front_page&hitsPerPage=30` | points, 댓글 수 |
| 뉴스 | GeekNews | `https://news.hada.io/rss/news` (Atom 1.0) | 없음 |
| 블로그 | Hugging Face 블로그, 직접 넣는 RSS | RSS·Atom | 없음 |

- 설정할 것: arXiv 카테고리(예: cs.CL, cs.LG, cs.CV), 관심 키워드, 추가 RSS 주소.
- arXiv RSS는 하루 한 번(미 동부 자정, 한국 시각 오후 1~2시) 갱신되고 주말·공휴일에는 새 글이 없다. 그 사이에는 다시 받지 않는다.
- arXiv API(`export.arxiv.org/api/query`)는 3초에 한 번, 연결 하나로 제한된다. 과거 논문 검색이 필요할 때만 쓴다.
- Papers with Code는 2025년 7월에 종료되어 Hugging Face 트렌딩 논문으로 넘어갔으므로 따로 받지 않는다.
- 실패한 소스는 그 회차만 건너뛴다. 소스마다 최소 갱신 간격을 둔다(arXiv 6시간, HF 논문 2시간, HF 모델·스페이스 3시간, HN 30분, 그 밖의 피드 1시간).
- 게시된 지 90일이 넘은 항목은 받아도 저장하지 않는다. Hugging Face 블로그 피드는 글 전체(900여 개)를 주기 때문이다.
- 피드 항목의 링크가 arXiv 논문이면 논문 항목으로 합친다.

## 3. 알고리즘

모두 직접 구현한다.

### 3.1 정규화
- 모든 소스를 공통 항목으로 바꾼다: `{id, kind(paper|model|space|news|post), title, url, authors, text, published, source, signals, arxiv_id, tags}`.
- 피드 요약의 HTML은 태그를 걷어 내고 엔티티를 풀어 텍스트로 만든다.
- URL·본문에서 arXiv id를 찾는다. 새 형식(`2511.01234`)과 옛 형식(`cs/0601001`)을 모두 받고, 버전(`v2`)은 뗀다. 정규식 없이 스캐너로 한다.

### 3.2 토큰화
- 영어: 소문자로 바꾸고, 불용어를 빼고, 간단한 어간 규칙(복수형·-ing·-ed)을 적용한다. `GPUs`·`LLMs`처럼 대문자 약어의 복수형은 `s`만 뗀다.
- 이름: `gpt-5`, `llama-3.1`처럼 `-`·`.`·`_`·`+`로 이어진 이름은 한 토큰으로 두고, 글자가 든 조각(`gpt`, `llama`)도 따로 넣는다. `Inkling`으로 `Inkling-2-Mini`를 찾을 수 있게 하려는 것이다.
- 한국어: 형태소 분석기 없이, 어절 끝의 조사(은·는·이·가·을·를·에서·으로 등)를 떼어 낸 단어 하나와 그 단어의 음절 2-gram을 넣는다. 두 음절 단어는 2-gram과 같으므로 단어만 넣는다.
- 문서: 제목을 두 번 넣어 무게를 두고, 카테고리와 본문을 잇는다.

### 3.3 중복 묶기
- 1차: arXiv id나 정규화 URL(`utm_*`·fragment 제거)이 같으면 한 항목으로 합치고 신호를 모은다. HF Daily Papers, arXiv, HN에 같은 논문이 올라오면 카드 하나가 된다. 메타데이터는 arXiv, HF, 일반 피드, HN 순으로 우선하며 같은 주 소스의 새 응답은 제목·링크와 비어 있지 않은 저자·본문을 갱신한다.
- 2차: 제목이 거의 같은 항목을 묶는다. 모델·스페이스는 소유자를 뗀 저장소 이름만 비교한다. 같은 회사의 다른 모델(`Inkling-2-Mini`, `Inkling-2-Small`)이 긴 소유자 이름 때문에 묶이지 않게 하려는 것이다.
  - 제목의 문자 3-gram으로 MinHash 서명(해시 64개)을 만들고, 16밴드 × 4행 LSH로 후보를 찾는다.
  - 후보는 실제 Jaccard를 다시 계산해 0.6 이상일 때만 잇는다. 이어진 항목들을 union-find로 "같은 소식" 묶음으로 만든다.
  - 단어 4개 미만인 짧은 제목은 정규화한 제목이 완전히 같을 때만 묶는다.

### 3.4 관심도
- 처음(학습 기록이 없을 때): 설정한 키워드와 카테고리를 질의로 보고 항목 텍스트와의 BM25 점수(k1=1.2, b=0.75, 말뭉치는 저장된 항목 전체)를 쓴다. BM25는 0~1 범위가 아니므로 그날 후보들 사이의 백분위로 바꾼다.
- 학습: 저장된 항목의 이벤트를 시간순으로 한 번 재생해 로지스틱 회귀를 만든다. 가중치 파일은 두지 않는다. 분석처럼 메모리에 캐시하고 받기·이벤트 기록·정리 때 버린다. 활성 특징만 `w -= lr·(weight·(p−y) + 1e-6·w)`로 갱신하고 `lr = 0.05 / (1 + t/1000)`이다. t는 갱신 횟수다.
  - 라벨과 표본 가중치:

    | 행동 | 라벨 | 가중치 |
    |---|---|---|
    | 열기 | 1 | 1 |
    | 저장, "이런 것 더" | 1 | 3 |
    | 숨기기, "이런 것 덜" | 0 | 3 |
    | 노출 후 같은 UTC 날짜에 열기·저장·더가 없음(항목당 하루 한 번) | 0 | 0.2 |

  - 특징은 중복을 뺀 이진 `t:<토큰>`, `s:<소스 키>`, `k:<종류>`, `c:<소문자 카테고리>`, `a:<소문자 저자>`, `bias`다. FNV-1a 해시를 2^18로 나눈 인덱스를 쓴다. 예측은 활성 가중치 합의 sigmoid다. 저장 취소·숨김 취소와 저장소에 없는 항목의 이벤트는 건너뛴다.
  - 관심도 = `(1−α)·BM25 백분위 + α·회귀 확률`, `α = min(1, 명시 라벨 수 / 200)`다. 명시 라벨은 열기·저장·더·숨기기·덜 이벤트 수다.
- 즉시 반영: now 이전 24시간의 숨기기·덜 항목과 TF-IDF 유사도 0.5 이상이면 합성 점수를 0.5배로 한다. 저장·더 항목과 유사하면 0.1을 더하고 최대 1.0으로 둔다. 각 보정은 한 번씩 적용한다.
- 탐색: α>0이거나 키워드가 있을 때만 10·20·30위에 넣는다. 아직 고르지 않았고 같은 소식이 실리지 않은 후보 중 관심도가 후보 중앙값 미만이고 인기가 가장 높은 것을 고른다. MMR 결과를 뒤로 밀고 전체 길이는 limit을 지킨다. 카드는 exploration으로 표시한다.

### 3.5 인기·신선도·합성 점수
- 인기: 소스마다 척도가 달라서, 최근 7일 같은 소스 항목들 사이의 백분위(0~1)로 바꾼다.
  - 소스마다 대표 신호 하나를 쓴다: HN points, HF 논문 upvotes, HF 모델·스페이스 트렌딩 점수.
  - 동률은 평균 순위로 처리한다. 신호가 없는 소스이거나 같은 소스 항목이 5개 미만이면 0.5로 둔다.
  - 여러 소스가 합쳐진 항목은 각 소스 백분위 중 가장 큰 값을 쓴다.
- 신선도: `exp(-나이/τ)`. τ는 뉴스 12시간, 블로그 2일, 논문 3일, 모델·스페이스 14일로 시작한다. 나이는 게시 시각(모델·스페이스는 저장소를 만든 시각)부터 잰다. 게시 시각이 미래면 나이를 0으로 둔다.
- 후보: 모델·스페이스는 최근 2일 안에 트렌딩 목록에서 본 것(`last_seen`), 나머지는 게시된 지 3일 안의 것이다. 처음 받은 시각으로 모델의 신선도를 재면 첫 받기 직후 모든 모델이 1.0이 되어 목록을 덮었기 때문에 이렇게 바꿨다.
- 키워드 관심도(학습 전): 키워드가 없으면 모두 0.5다. 있으면 BM25 점수가 0인 항목은 0, 0보다 큰 항목은 그들 사이 백분위 p로 `0.5 + 0.5·p`를 준다. 키워드에 맞는 항목이 항상 맞지 않는 항목보다 위에 오게 하려는 것이다.
- 합성: `0.5·관심도 + 0.3·인기 + 0.2·신선도`로 시작하고 CLI(`rank --weights`)로 조정한다. 세 값은 모두 0~1이다.

### 3.6 다양성
- MMR로 순위를 다시 매긴다. 첫 항목은 합성 점수가 가장 높은 것이다. 그다음은 `λ·점수 − (1−λ)·max(이미 고른 항목과의 유사도)`가 가장 큰 것이다. λ는 0.7로 시작한다.
- 유사도는 TF-IDF 벡터의 코사인이다. TF는 `1+log(tf)`, 벡터는 L2 정규화한다. 토큰이 없는 항목의 유사도는 0이다.
- 고르는 동안 지키는 규칙:
  - 같은 소식 묶음에서는 한 항목만 싣고, 카드에 "같은 소식 n곳"을 보인다.
  - 10개씩 끊은 구간마다 한 소스는 5개, 한 갈래(논문, 모델·스페이스, 뉴스, 글)는 4개까지다. 조건을 만족하는 후보가 없으면 묶음 규칙만 지키고 나머지를 채운다.

### 3.7 핵심 문장·태그·트렌드
- 핵심 문장: 텍스트가 충분한 항목(논문 초록, 피드 본문)에서 TextRank로 1~2문장을 골라 카드에 보여 준다. LLM 요약을 대신하는 부분이다.
  - 문장 사이 TF-IDF 코사인으로 그래프를 만들고 PageRank(d=0.85)를 돌린다. 다른 문장과 이어지지 않은 문장은 기본값 `(1−d)/N`만 받는다.
  - 문장이 3개 미만이면 첫 문장을 쓴다.
- 태그: 항목마다 TF-IDF 상위 3~5개 단어를 태그로 붙인다. 두 항목 이상에 나온 단어만 쓰고(태그를 눌렀을 때 목록이 하나뿐이면 쓸모가 없다), 제목에 든 단어는 무게를 두 배로 한다. 태그를 누르면 같은 태그의 목록이 나온다.
- 떠오르는 키워드: Word 토큰마다 게시 시각의 UTC 날짜별로 그 토큰이 든 항목 수를 센다. 중복 토큰과 미래 게시물은 세지 않는다. 오늘은 now 이전 24시간이며, 비교 기준은 그 구간 시작일 전의 온전한 UTC 14일 평균이다.
  - `z = (최근 24시간 수 − 지난 14일 하루 평균) / √(지난 14일 하루 평균 + 1)`로 계산한다(포아송 근사라 분산 0 문제가 없다).
  - 최근 24시간에 3개 이상 나온 토큰 중 z가 큰 순서로 보여 준다.

### 3.8 검색
- 역색인(토큰 → 항목 목록)과 BM25로 앱 안 검색을 한다.

## 4. 저장

- 앱의 Application Support 폴더에 Rust가 직접 쓴다.
  - `items.jsonl`: 항목
  - `events.jsonl`: 사용자 행동(노출 포함). 저장함은 마지막 save/unsave, 숨김은 마지막 hide/unhide로 정한다. 숨긴 항목은 모든 탭에서 빠지고, 저장한 항목은 90일이 지나도 지우지 않는다.
  - `state.json`: 소스별 마지막 갱신 시각
- 저장하지 않은 항목은 90일이 지나면 지운다. 수천 건 수준이라 시작할 때 모두 메모리에 올린다. SQLite는 쓰지 않는다.
- 파일은 같은 디렉터리에 고유 이름으로 배타 생성한 임시 파일에 완전히 쓴 뒤 rename해서 파일 하나의 교체를 원자적으로 한다. 여러 파일의 일관성과 전원 손실 때의 내구성까지 보장하지는 않는다.

## 5. 앱 화면

- 탭: 오늘(전체 순위) · 논문 · 모델 · 뉴스 · 저장함
- 카드: 제목, 출처·시간, 신호(▲ upvotes, points), 태그, 핵심 문장, "같은 소식 n곳"
- 동작: 누르면 Safari 뷰로 연다. 길게 누르면 저장, 숨기기, "이런 것 더", "이런 것 덜"이 나온다.
- 설정: arXiv 카테고리, 키워드, RSS 추가, 학습 초기화
- 갱신: 앱을 열 때와 당겨서 새로고침할 때 받는다. `BGAppRefreshTask`도 등록하지만, 실행 시점은 iOS가 정하므로 그것에 기대지 않는다.
- 대상: iOS 17 이상, 한국어 화면

## 6. 디렉터리 구조

```
daily-gazette/
├── Cargo.toml                 워크스페이스
├── core/                      Rust 코어 (staticlib + rlib)
│   ├── tests/sources.rs       소스별 고정 샘플 통합 테스트
│   └── src/
│       ├── lib.rs             Core: 받기 계획, 응답 반영, 저장
│       ├── ffi.rs             C ABI (4단계)
│       ├── json.rs, xml.rs, html.rs, url.rs, time.rs
│       ├── item.rs, config.rs, store.rs
│       ├── sources/{arxiv,feed,hf,hn}.rs
│       ├── text/{token,minhash,tfidf,bm25,textrank,trend}.rs
│       ├── rank/{mod,learn,popularity,mmr}.rs
│       └── store.rs
├── cli/                       Mac용 CLI (curl로 받기)
├── .github/                   CI, PR·이슈 템플릿, Dependabot
├── ios/                       Xcode 프로젝트 (SwiftUI)
├── scripts/build-xcframework.sh
└── tests/fixtures/            소스별 응답 샘플
```

## 7. 의존성

외부 크레이트는 쓰지 않는다.

- 네트워크를 URLSession에 맡겨서 이전 계획의 `ureq`·`rustls`가 빠졌다. 원문 표시는 Safari 뷰에 맡겨서 `scraper`도 빠졌다. Safari 뷰는 추출한 본문을 코어에 돌려주지 않는다.
- 피드 XML도 직접 파싱한다. 필요한 것은 요소·속성·텍스트·CDATA·주석·처리 명령, XML 기본 엔티티와 숫자 참조, 네임스페이스 해석이다. 피드는 1 MB 이하라 트리로 한 번에 읽는다. 닫는 태그가 어긋나면 가장 가까운 같은 이름의 열린 요소까지 닫는다. UTF-8이 아닌 인코딩 선언과 128단계를 넘는 중첩은 오류로 본다. 처음에는 `quick-xml`을 쓰려 했지만, 이 범위는 직접 만들 수 있어 뺐다.
- Swift 쪽은 시스템 프레임워크만 쓴다: SwiftUI, Foundation, SafariServices, BackgroundTasks.
- 직접 만드는 것: JSON, XML, 날짜 파싱, HTML 태그 제거, URL 정규화, 토큰화·어간, MinHash·LSH, TF-IDF, BM25, TextRank, 로지스틱 회귀, MMR, 트렌드 z-점수, 역색인, 저장 형식, C ABI, XCFramework 빌드 스크립트.

## 8. 단계별 진행

각 단계는 완료 조건을 만족하고 커밋한 뒤 다음으로 넘어간다.

| 단계 | 내용 | 완료 조건 |
|---|---|---|
| 0 | 워크스페이스, AGENTS.md, .gitignore, GitHub 저장소·CI·템플릿·보호 규칙 | `cargo test` 통과, CI의 macOS 러너에서 iOS 두 타깃 `cargo build` 성공. 로컬 Xcode·rustup은 4단계 전까지 준비한다. |
| 1 | 수집: 소스 파서, 정규화, 저장, `gazette-cli fetch` | 소스별 고정 샘플 테스트 통과, 실제로 받은 항목이 터미널에 나온다 |
| 2 | 텍스트: 토큰화, TF-IDF, 중복 묶기, BM25 검색, TextRank, 태그 | 고정 데이터에서 같은 논문이 한 묶음이 되고, 검색 결과가 기대한 순서로 나온다 |
| 3 | 순위: 인기 백분위, 신선도, 키워드 관심도, MMR, `gazette-cli rank` | 상위 10개에 같은 출처가 5개를 넘지 않고 같은 소식 묶음이 두 번 나오지 않는다. 실제 데이터로 뽑은 오늘 목록을 직접 보고 납득한다(가중치 조정). |
| 4 | iOS: C ABI, XCFramework 스크립트, SwiftUI 목록·설정, URLSession 받기, 노출 기록 | 시뮬레이터에서 오늘 목록이 뜨고 글이 열린다. CI의 macOS 러너에서 앱을 빌드해 시뮬레이터로 실행하고 화면을 찍어 확인한다(`scripts/simulator-smoke.sh`). |
| 5 | 학습: 로지스틱 회귀, 즉시 반영, 탐색 슬롯, 떠오르는 키워드, `gazette-cli eval` | 합성 데이터에서 한 주제를 세 번 숨기면 그 주제 항목들의 평균 순위가 내려가는 것을 테스트로 확인한다 |
| 6 | 실기기 설치, 백그라운드 갱신, 다듬기 | 실기기에서 일주일 동안 매일 쓴다 |
| 7 | 선택: 위젯, iCloud 동기화, Mac 앱, EPUB 내보내기 | 6단계 사용 경험으로 정한다 |

### 형상관리

- 저장소: `https://github.com/Damorisu/daily-gazette`. 규칙의 원본은 AGENTS.md다.
- 단계마다 마일스톤과 이슈를 하나씩 두고, `stage-<번호>-<이름>` 브랜치에서 일한 뒤 PR로 병합한다.
- CI(GitHub Actions): Linux에서 `cargo fmt --check`·`clippy -D warnings`·`cargo test`를, macOS 러너에서 iOS 두 타깃 빌드를 한다. 4단계부터는 Xcode 빌드와 시뮬레이터 테스트를 더한다.
- `main`은 보호한다: PR로만 병합하고, CI 두 작업이 통과해야 한다. squash merge만 쓴다.
- 단계가 끝나면 `v0.<단계>.0` 태그와 GitHub Release를 만든다. Dependabot이 Actions 버전을 매주 확인한다.

## 9. 테스트

- 단위: 소스 파서(고정 샘플), JSON·날짜, MinHash의 Jaccard 추정 오차, BM25·TF-IDF의 손 계산 값, TextRank, 합성 데이터로 로지스틱 회귀 수렴, MMR.
- 순위 평가(`gazette-cli eval`, 5단계): 노출 날짜 앞 70%로 시작하고 뒤 30%의 날짜마다 그날 이전 이벤트로 학습한다. 그날 노출된 저장 항목을 예측 확률과 인기 점수로 각각 정렬한다. 상위 최대 10개 중 당일 열기·저장·더 비율과 날짜별 평균을 출력한다. 노출 날짜가 2일 미만이면 오류를 낸다.
- C ABI: Rust 테스트에서 C ABI 함수를 직접 불러 열기·받기·목록·해제가 짝이 맞는지 확인한다.
- iOS: 시뮬레이터 화면을 찍어 확인한다.

## 10. 위험

- API 변경: Hugging Face API는 바뀔 수 있다. 소스마다 파서를 나누고, 파싱에 실패하면 그 회차만 건너뛰고 기존 항목은 유지한다.
- arXiv 분량: cs 분야는 하루 수백 편이다. 카테고리를 좁히고, 관심도 상위만 보여 준다.
- 콜드 스타트: 처음에는 학습 기록이 없으므로 키워드 BM25로 시작한다.
- 백그라운드 갱신: 시점이 보장되지 않으므로 앱을 열 때 받는 것을 기본으로 한다.
- 서명: 무료 Apple ID로 설치한 앱은 7일이 지나면 실행되지 않아 Xcode로 다시 설치해야 한다. 유료 개발자 프로그램은 1년이다.
- 백그라운드 갱신: 실행되면 약 30초 안에 끝내야 한다. 받기와 순위 계산을 그 안에 마치도록 소스별로 시간을 제한한다.

## 11. 정해야 할 것

- Xcode 설치와 Homebrew Rust를 rustup으로 바꾸는 일(이 Mac의 설정 변경)
- Apple 개발자 프로그램(유료) 가입 여부: 무료 Apple ID는 7일마다 다시 설치해야 한다.
- 처음 쓸 arXiv 카테고리와 관심 키워드. 정하기 전에는 cs.CL·cs.LG·cs.AI로 시작한다.
