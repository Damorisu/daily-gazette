# Daily Gazette 계획

논문, IT 뉴스, 허깅페이스 소식을 한곳에서 보는 Android 앱(APK)을 만든다. LLM은 쓰지 않는다. 수집, 중복 묶기, 관심도, 순위는 직접 구현한 알고리즘으로 한다.

- 이전 계획(EPUB을 만들어 이북 리더기로 발송)은 접었고 7단계에서도 EPUB 내보내기는 하지 않는다.

## 0. Android 전환과 Rust 구성

iOS에서 Android 앱(APK)으로 전환한 이유는 배포 제약 때문이다.

- iOS는 무료 Apple 계정이면 7일마다 다시 설치해야 하고, 기한 없이 쓰려면 유료 개발자 계정(연 $99)이 필요하다.
- 웹 앱은 arXiv·GeekNews·Hugging Face 블로그가 브라우저 직접 요청(CORS)을 막아 별도 서버가 필요하다.
- Android는 직접 만든 키로 서명한 APK를 기한 없이 설치할 수 있다.
- 사용자 요청("안드로이드도 가능하면 Rust로 바꾸고 Swift는 아예 없애라")에 따라 Swift 코드는 저장소에 남기지 않았고(iOS 앱은 `v0.5.0` 태그에만 보관), 초기 Java Android 화면(`v0.6.0`·`v0.6.1`)도 Rust(Slint) 화면과 Rust(`ureq`) 받기로 바꿨다.

구성은 이렇다.

- `core/`는 외부 크레이트 없는 Rust 코어 라이브러리(`rlib`)로 수집 계획, 파싱, 알고리즘, 저장을 맡는다.
- `app/`(패키지 `gazette-app`, 라이브러리 `gazette`)이 Android용 동적 라이브러리(`cdylib`, `libgazette.so`)로 빌드되어 Slint 화면(`NativeActivity`의 `android_main`), `ureq` 3 + `rustls` 병렬 받기, 프로세스 전역 엔진, 백업과 JNI 경계를 맡는다. 타깃은 `aarch64-linux-android`(`arm64-v8a`)와 `x86_64-linux-android`(`x86_64`)이며, NDK 링커·`llvm-ar`와 `libc++_shared.so` 명시 링크·동봉, 미해결 심볼 검사와 16KB 페이지 링크 옵션(`-Wl,-z,max-page-size=16384`)을 쓴다.
- `android/`는 AndroidX·Gradle 없이 `NativeActivity` 매니페스트(`android.app.lib_name = gazette`, `hasCode="true"`)와 Android가 Java 클래스를 요구하는 최소 구성요소(`Native`, `RefreshJob`, `GazetteWidget`, `WidgetService`, `WidgetOpenActivity`, `BackupActivity`)만 둔다.
- Mac에서 `cargo run -p gazette-app -- --data <폴더>`로 같은 Slint 화면을 데스크톱 창으로 미리 볼 수 있어 에뮬레이터보다 가볍다.
- Java와 Rust 사이는 외부 바인딩 생성기 없이 `Native` 클래스의 정적 JNI 함수 5개(`feed`, `refresh`, `event`, `exportBackup`, `importBackup`)로 UTF-8 JSON 바이트 배열만 주고받는다. Rust에서 외부 브라우저 열기, 백업 화면 실행, 위젯 갱신, `RefreshJob` 예약도 JNI로 부른다.
- 빌드 스크립트 `scripts/build-apk.sh`가 `gazette-app` 크로스 빌드부터 `aapt2` → `javac` → `d8` → `zipalign -P 16` → `apksigner`까지 한 번에 묶어 APK를 만든다. `--check` 옵션은 NDK 없이 Java·리소스·DEX만 검사한다. Slint Android Java 도우미는 빌드 스크립트가 내장하므로 Gradle이나 `cargo-apk` 없이 `.so`만으로 APK를 구성한다.
- 배포는 GitHub Actions가 맡는다. PR마다 APK를 만들어 에뮬레이터로 실행하고 화면과 로그를 남긴다. 태그마다 GitHub Secrets의 같은 키로 서명한 APK를 GitHub Release에 붙인다. 같은 키와 더 큰 `versionCode`로 덮어 설치하면 앱 데이터가 유지되고, 키를 잃어 다시 설치할 때는 설정의 백업 내보내기·가져오기로 데이터를 보존한다. 폰에서는 Release에서 APK를 받아 설치하거나 Obtainium(PAT로 비공개 저장소 지원)으로 자동 업데이트한다.

## 1. 구조

```
Android 연결(작은 Java) ─ NativeActivity 매니페스트, RefreshJob, GazetteWidget·WidgetService·WidgetOpenActivity, BackupActivity
   │  JNI (Native.* ↔ app/src/android.rs, UTF-8 JSON 바이트 배열)
Rust 앱(app/, libgazette.so) ─ Slint 화면, ureq+rustls 병렬 받기, 프로세스 전역 엔진, 백업, 데스크톱 창
   │  Rust 직접 호출(rlib)
Rust 코어(core/) ─ 받을 주소 계획 → 응답 파싱 → 정규화 → 중복 묶기 → 점수 → 순위 → 저장·검색
   │
Mac CLI(cli/) ─ 같은 코어 + curl로 터미널에서 받기·순위 확인·가중치 조정
```

- 네트워크 요청은 앱(`app/src/engine.rs`)의 `ureq` 3 + `rustls`가 백그라운드 스레드에서 소스별로 병렬 실행한다. 코어(`core/`)가 받을 주소 목록을 내주면 앱이 받아 응답 바이트를 코어에 넘긴다. 그래서 코어에는 HTTP·TLS 의존성이 없다.
- 코어는 "바이트를 받아 데이터를 내놓는" 순수 라이브러리(`rlib`)라 Mac·Linux에서 고정 샘플로 테스트할 수 있다.
- 같은 `app/` 크레이트를 Android에서는 `NativeActivity`의 `android_main`으로, Mac에서는 `cargo run -p gazette-app -- --data <폴더>`로 데스크톱 창에서 실행한다.
- Mac CLI(`gazette-cli`)는 외부 크레이트 없이 macOS의 `curl`을 하위 프로세스로 불러 받는다. 기본 설정과 URL 글로빙을 끄고 HTTP·HTTPS 요청과 리다이렉트만 허용한다. 응답은 배타 생성한 전용 임시 디렉터리에 받는다. 알고리즘은 앱 없이 터미널에서 다듬는다.
- 글을 열 때는 Android에서 JNI로 `Intent(ACTION_VIEW)`를 보내 외부 브라우저로 열고(데스크톱에서는 `open`·`xdg-open`), 앱 안의 본문 표시에는 별도 추출을 두지 않는다. 핵심 문장에는 소스가 제공한 초록·피드 텍스트만 쓴다. 논문은 arXiv 초록 페이지와 PDF 링크를 함께 제공한다.

프로세스 전역 엔진과 JNI 경계(Java 선언 `android/java/io/github/damorisu/gazette/Native.java`, JNI 구현 `app/src/android.rs`, 안전한 연산 디스패치 `core/src/api.rs`):

```java
static native byte[] feed(byte[] dataDir, byte[] queryJson);
static native byte[] refresh(byte[] dataDir, boolean force);
static native byte[] event(byte[] dataDir, byte[] eventJson);
static native byte[] exportBackup(byte[] dataDir);
static native byte[] importBackup(byte[] dataDir, byte[] backupJson);
```

- `app/`은 `rlib`과 `cdylib`(`libgazette.so`)으로 빌드해 `android_main`과 위 `Native` JNI 함수를 함께 내보낸다. `NativeActivity`와 백그라운드 `RefreshJob`·위젯·백업 액티비티가 같은 `.so`를 공유하며, `android_main`이 실행되지 않은 프로세스 상태에서도 JNI가 동작한다.
- `dataDir`은 `Context.getFilesDir()`의 절대 경로이며 Rust의 `AndroidApp::internal_data_path()`와 같다. Rust는 프로세스 전역 엔진(`OnceLock<Arc<Engine>>`) 하나를 `dataDir`로 열어 화면과 JNI가 `Mutex<Option<Core>>`로 함께 쓴다. 같은 폴더를 두 `Core`가 동시에 열지 않는다.
- Java → Rust 계약(모든 문자열은 UTF-8 `byte[]`, 오류는 항상 `{"error":"..."}`):
  - `feed(dataDir, queryJson)`: 위젯용 피드 JSON(예: `{"tab":"today","limit":8}`).
  - `refresh(dataDir, force)`: 블로킹 받기 후 `{"failures":[...]}` 반환, 완료 시 위젯 갱신 호출. 백그라운드 스레드에서 부른다.
  - `event(dataDir, eventJson)`: 행동 기록 후 `{"recorded":bool}` 반환.
  - `exportBackup(dataDir)`: 백업 JSON(`{"version":1,"config":...,"events":"<jsonl>","saved_items":"<jsonl>"}`) 반환.
  - `importBackup(dataDir, backupJson)`: 형식 검증 뒤 같은 잠금 안에서 코어를 닫고 파일을 교체해 다시 열어 `{"ok":true}` 또는 오류 반환. 실패하면 이전 파일로 복구한다.
- Rust → Java 호출(`app/src/android.rs`에 보관한 `AndroidApp`의 `JavaVM`과 `Activity` 사용):
  - 시작 시 `RefreshJob.schedule(Context)` 호출로 1시간 주기 백그라운드 받기를 등록한다. 이미 등록된 작업의 주기가 다르면(예: 3시간이던 v1.0.0) 다시 등록한다.
  - 링크 열기는 `Intent(ACTION_VIEW)`로 외부 브라우저를 연다.
  - 백업은 `BackupActivity`를 extra `mode`=`export`|`import`로 시작한다.
  - 받기 완료 시 `GazetteWidget.updateAll(Context)` 정적 메서드를 불러 위젯을 갱신한다.
- 코어 디스패치(`core/src/api.rs`)는 연산 1~6(1 받기 계획, 2 응답 반영·보존 기간 정리, 3 피드, 4 이벤트, 5 설정 읽기, 6 설정 쓰기)을 유지한다.
  - 피드 질의(연산 3): `{tab: today|papers|models|news|saved, search?, tag?, limit?}`(비우면 기본값, limit 1~200, 기본 50). 뉴스 탭에는 블로그 글도 들어간다. 응답: `{tab, count, items: [카드], trending?: [{term, count, z}]}`. 오늘 탭에서 검색·태그가 없을 때만 떠오르는 키워드를 최대 8개 넣는다. 카드: `{id, kind, title, url, sources, published, signals: [{label, value}], tags, key_sentence, story_size, links, saved, exploration}`.
  - 이벤트(연산 4): `{item_id, action: impression|open|save|unsave|hide|unhide|more|less, at?}`. 응답 `{recorded}`. 노출은 항목마다 UTC 날짜별 하루 한 번만 기록한다. 검색·태그 없는 오늘·논문·모델·뉴스 목록의 상위 5개를 앱의 수동 새로고침(설정 포함) 직전과 앱이 백그라운드로 갈 때(`MainEvent::Pause`) 기록한다. 자동 받기·RefreshJob·위젯은 기록하지 않는다.
  - 설정(연산 5·6): 연산 5는 `config.json`과 같은 꼴을 돌려주고, 연산 6은 빠진 값을 기본값으로 채워 저장한 뒤 저장된 설정을 돌려준다.

안전 계약:
- `unsafe`는 `app/src/android.rs`에만 둔다. 외부 JNI 크레이트 없이 `JNIEnv`·`JavaVM` 함수표를 직접 부른다. 주석 규칙 때문에 코드에는 `# Safety` 문서를 두지 않고 `app/src/android.rs`에서만 clippy의 `missing_safety_doc`을 끈다.
- 인자로 받은 바이트 배열은 호출하는 동안 Rust가 복사해 읽고 보관하지 않는다. 응답은 새 `byte[]`로 돌려준다.
- 실패는 `{"error": "..."}` JSON으로 돌려준다. `app/src/android.rs`와 `core/src/api.rs`가 `catch_unwind`로 panic을 잡아 오류로 바꾸므로 panic이 JNI 경계를 넘어가지 않는다. JNI 호출 중 Java 예외가 생기면 확인한 뒤 지운다.
- 엔진의 `core` 잠금과 `refresh` 잠금으로 동시 갱신과 백업 파일 교체를 직렬화한다.

받기 계약:
- 계획(`Core::fetch_plan`): `Request { id, url, headers, timeout_ms }`. `headers`에는 `User-Agent`와 지난번 응답의 `ETag`·`Last-Modified`로 만든 조건부 요청 헤더가 들어간다(강제 갱신 시 제외).
- 전송(`app/src/engine.rs`): `ureq` 3 + `rustls`(ring, `webpki-roots`)로 소스별 스레드에서 병렬 요청한다. 응답 본문은 최대 16MB까지 읽고, 전송 오류·시간 초과는 `status = 0`으로 넘겨 다음 회차에 다시 받는다. 304는 변화 없음이다.
- 반영(`Core::ingest` + `Core::prune`): UTF-8만 받으며 다른 인코딩이면 그 소스를 오류로 기록한다. EUC-KR 소스가 생기면 그때 `encoding_rs`를 판단한다. 모든 응답 반영 뒤 보존 기간 정리를 실행한다.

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
- 실패한 소스는 그 회차만 건너뛴다. 소스마다 최소 갱신 간격을 둔다(arXiv 1시간, HF 논문·모델·스페이스 15분, HN 5분, 그 밖의 피드 15분). ETag·If-Modified-Since 조건부 요청으로 바뀌지 않은 응답은 본문 없이 끝난다.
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
- 본 항목 보정: 최근 14일 노출 UTC 날짜 수 k에 따라 즉시 반영 뒤 max(0.5^k, 0.1)을 곱한다. 같은 기간 연 항목은 0.5를 더 곱한다. 가장 최근의 미래가 아닌 노출 시각(없으면 0)과 항목 id의 해시로 만든 u∈[0,1)에 대해 0.04·u를 더한다. 같은 이벤트면 탭 전환에도 순서가 같다. CLI 설명에는 노출 일수와 최종 배수를 표시한다.
- 탐색: α>0이거나 키워드가 있을 때만 10·20·30위에 넣는다. 아직 고르지 않았고 같은 소식이 실리지 않은 후보 중 관심도가 후보 중앙값 미만이고 인기×본 항목 배수+0.04·u가 가장 큰 것을 고른다. MMR 결과를 뒤로 밀고 전체 길이는 limit을 지킨다. 카드는 exploration으로 표시한다.

### 3.5 인기·신선도·합성 점수
- 인기: 소스마다 척도가 달라서, 최근 7일 같은 소스 항목들 사이의 백분위(0~1)로 바꾼다.
  - 소스마다 대표 신호 하나를 쓴다: HN points, HF 논문 upvotes, HF 모델·스페이스 트렌딩 점수.
  - 동률은 평균 순위로 처리한다. 신호가 없는 소스이거나 같은 소스 항목이 5개 미만이면 0.5로 둔다.
  - 여러 소스가 합쳐진 항목은 각 소스 백분위 중 가장 큰 값을 쓴다.
- 신선도: `exp(-나이/τ)`. τ는 뉴스 12시간, 블로그 2일, 논문 3일, 모델·스페이스 14일로 시작한다. 나이는 게시 시각(모델·스페이스는 저장소를 만든 시각)부터 잰다. 게시 시각이 미래면 나이를 0으로 둔다. 트렌딩에 오래 머무는 모델·스페이스는 아래 본 항목 보정으로 내린다.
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
- 트렌드는 제목의 Word 토큰만 세며 메타데이터, 영문 소문자 2자 이상 + 점 + 소문자 2자인 카테고리 꼴, 2자 이하 영문 토큰(ai 제외)을 뺀다.
- 떠오르는 키워드: Word 토큰마다 게시 시각의 UTC 날짜별로 그 토큰이 든 항목 수를 센다. 중복 토큰과 미래 게시물은 세지 않는다. 오늘은 now 이전 24시간이며, 비교 기준은 그 구간 시작일 전의 온전한 UTC 14일 평균이다.
  - 비교 기준 14일 중 항목이 있는 UTC 날짜가 3일 미만이면 빈 배열을 반환한다. 본문과 카테고리는 세지 않는다.
  - `z = (최근 24시간 수 − 지난 14일 하루 평균) / √(지난 14일 하루 평균 + 1)`로 계산한다(포아송 근사라 분산 0 문제가 없다).
  - 최근 24시간에 3개 이상 나온 토큰 중 z가 큰 순서로 보여 준다.

### 3.8 검색
- 역색인(토큰 → 항목 목록)과 BM25로 앱 안 검색을 한다.

## 4. 저장

- 앱 내부 저장소(`Context.getFilesDir()`)에 Rust가 직접 쓴다.
  - `items.jsonl`: 항목
  - `events.jsonl`: 사용자 행동(노출 포함). 저장함은 마지막 save/unsave, 숨김은 마지막 hide/unhide로 정한다. 숨긴 항목은 모든 탭에서 빠지고, 저장한 항목은 90일이 지나도 지우지 않는다.
  - `state.json`: 소스별 마지막 갱신 시각
  - `config.json`: arXiv 카테고리, 소스 스위치, 피드 목록, 관심 키워드
- 저장하지 않은 항목은 90일이 지나면 지운다. 수천 건 수준이라 시작할 때 모두 메모리에 올린다. SQLite는 쓰지 않는다.
- 파일은 같은 디렉터리에 고유 이름으로 배타 생성한 임시 파일에 완전히 쓴 뒤 rename해서 파일 하나의 교체를 원자적으로 한다. 여러 파일의 일관성과 전원 손실 때의 내구성까지 보장하지는 않는다.

## 5. 앱 화면

- 대상: Android API 26 이상, 한국어 Slint 화면(`app/src/ui/main.slint`). Android에서는 `NativeActivity`로 Rust 앱을 실행하고 Java는 작업 예약·위젯·백업만 연결한다(AndroidX·Gradle 없음). Mac에서는 `cargo run -p gazette-app -- --data <폴더>`로 같은 화면을 데스크톱 창으로 미리 본다(`--smoke`는 3초 뒤 종료).
- 실행 구조: 앱의 프로세스 전역 엔진이 `Mutex`로 코어를 공유한다. 피드 계산과 `ureq` 병렬 받기는 백그라운드 스레드에서 실행하고 Slint 이벤트 루프에서 화면만 갱신한다. 받기는 계획·병렬 전송·반영·보존 기간 정리 순서다. 백업 가져오기는 같은 잠금 안에서 코어를 닫고 파일을 교체한 뒤 다시 연다.
- 아래 탭 5개: 오늘(전체 순위) · 논문 · 모델 · 뉴스 · 저장함.
- 창 크기는 화면을 따르고 데스크톱에서만 처음에 460x820으로 연다. 카드 열 수는 창 너비(여백 제외)/360px의 내림을 1~3으로 자른 값이라 폰은 1열, 태블릿 세로는 2열, 가로는 3열이다. 설정 화면은 최대 너비 720px로 가운데 둔다. 회전·분할 화면·크기 변경 때 액티비티를 다시 만들지 않는다(`configChanges`에 `screenLayout` 포함). 화면 여백에 시스템 안전 영역을 더한다. 키워드·태그 칩은 한 줄에 완전히 들어가는 것만 표시하고, 목록은 스크롤 막대 없이 세로로 움직인다.
- 검색과 트렌드: 목록 도구줄에 검색창·지우기·설정·새로고침을 둔다. 키워드 칩을 누르면 검색하고 검색·태그 거르기 중에는 조건 알약과 지우기를 보여 준다. 빈 목록은 순위·저장함·거르기별 안내를 가운데 둔다.
- 디자인: iOS 느낌의 둥근 모양을 빌리되 과하지 않게 한다. 밝은 모드는 배경 #F2F2F7·카드 #FFFFFF·강조 #007AFF, 밤 모드는 배경 #000000·카드 #1C1C1E·강조 #0A84FF이고 시스템·밝게·어둡게 선택을 따른다. 선택은 config.json의 theme(system·light·dark)에 저장하고 빠진 값과 알 수 없는 값은 system으로 읽는다. 카드는 테두리 없이 모서리 20px(밝은 모드는 옅은 그림자), 검색창·버튼 14px, 칩·종류 배지·탭 선택 표시는 알약 모양이다. 종류 배지는 종류 색 15% 바탕에 종류 색 글자다. 아래 탭은 둥근 막대 안에서 고른 탭을 강조 색 알약으로 표시한다. 설정은 iOS 설정처럼 둥근 묶음 카드와 스위치로 나눈다. 기호 글자는 Android 글꼴에서 네모로 나올 수 있어 쓰지 않고, 돋보기 같은 아이콘은 `Path`로 그린다.
- 카드(`ListView`): 종류(`논문`·`모델`·`스페이스`·`뉴스`·`글`), 출처·시간, 제목, 저장한 항목의 "저장됨" 알약, 핵심 문장, 신호(upvotes·points 등), "같은 소식 n곳", 탐색 표시, 태그 칩. 태그를 누르면 같은 태그 목록으로 걸러 본다.
- 동작: 카드를 누르면 외부 브라우저로 원문을 열고 열기 이벤트를 기록한다. 길게 누르면(`ContextMenuArea`) 팝업 메뉴에서 저장(또는 저장 취소), "이런 것 더", "이런 것 덜", 숨기기, 항목 링크를 고른다.
- 설정 화면: 머리는 왼쪽 꺾쇠·목록 버튼과 가운데 설정 제목만 둔다. 소스·테마는 즉시 저장하고 관심 키워드·카테고리는 Enter 또는 목록 복귀 때 변경된 값만 저장한다. 화면 선택, 관심 키워드, arXiv 카테고리, 소스 스위치(허깅페이스 논문·모델·스페이스, Hacker News), RSS·Atom 피드 편집, 백업 내보내기·가져오기(Android는 `BackupActivity`의 SAF 파일 선택기, 데스크톱은 데이터 폴더의 `backup.json`), 지금 모두 새로 받기, `AboutSlint`(Slint Royalty-free 2.0 표시).
- 목록 이동: 받기 완료·다른 탭·검색·검색 지우기·태그·키워드 선택 뒤 맨 위로 간다. 같은 탭은 약 250ms로 맨 위로 이동한다. 카드의 저장·숨기기·추천 동작은 거르기와 스크롤을 유지한다. 카드 오른쪽 위 Path 점 세 개 버튼과 길게 누르기로 같은 메뉴를 연다.
- 뒤로 가기: Android Back과 Escape는 설정이면 저장 후 목록으로, 검색·태그 거르기 중이면 조건을 지우고 맨 위로 간다. 나머지는 시스템에 넘긴다.
- 상태 알림: 받는 중에는 새로고침 버튼에 Spinner와 받는 중을 표시하고 비활성화한다. 결과·저장 안내는 아래 탭 위에 겹친 둥근 알림으로 3초, 오류는 5초 표시한다. 목록 높이는 바뀌지 않는다.
- 홈 화면 위젯(`GazetteWidget`·`WidgetService`·`WidgetOpenActivity`): 오늘 상위 8개 항목을 홈 화면에 보여 준다. 항목을 누르면 외부 브라우저로 원문을 열고 `Native.event`로 열기 이벤트를 기록한다. 제목을 누르면 앱을 연다. 앱·백그라운드 받기와 백업 복원 뒤 위젯을 갱신한다.
- 갱신: 앱을 켜면 저장된 목록을 먼저 보여 주고 바로 받는다(소스별 최소 간격만 따른다). 백그라운드에서 5분 이상 있다가 돌아오면(`MainEvent::Resume`) 설정을 다시 읽고 받는다. 5분 미만이면(기사를 읽고 돌아온 경우) 설정만 다시 읽고 목록 순서·스크롤을 그대로 둔다. 새로고침 버튼으로도 받는다. 완료 상태는 “받기 완료 · 새 소식 n개 · 오류 m곳”으로 이번 받기의 신규 항목 수와 실패 소스 수를 표시한다. `JobScheduler`(`RefreshJob`)로 네트워크가 연결된 상태에서 1시간마다 영속 백그라운드 받기를 등록한다.

## 6. 디렉터리 구조

```
daily-gazette/
├── Cargo.toml                 워크스페이스(기본 멤버: core, cli)
├── core/                      Rust 코어 (rlib, 외부 크레이트 없음)
│   ├── tests/                 고정 샘플·알고리즘 통합 테스트
│   │   ├── common/mod.rs
│   │   └── {sources,text,rank,learn}.rs
│   └── src/
│       ├── lib.rs             Core: 받기 계획, 응답 반영, 피드, 저장
│       ├── api.rs             안전한 연산 1~6 JSON 디스패치
│       ├── json.rs, xml.rs, html.rs, url.rs, time.rs
│       ├── item.rs, config.rs, events.rs, feed.rs, store.rs
│       ├── sources/{mod,arxiv,feed,hf,hn}.rs
│       ├── text/{mod,token,minhash,tfidf,bm25,textrank,trend}.rs
│       └── rank/{mod,learn,popularity,mmr}.rs
├── cli/                       Mac용 CLI (curl로 받기, 외부 크레이트 없음)
├── app/                       Rust 앱 (gazette-app → libgazette.so, rlib·cdylib)
│   └── src/                   lib.rs, engine.rs, ui.rs, ui/main.slint, android.rs(JNI·유일한 unsafe), main.rs
├── android/                   Android 연결 (NativeActivity + 최소 Java, AndroidX·Gradle 없음)
│   ├── AndroidManifest.xml
│   ├── java/io/github/damorisu/gazette/
│   │   ├── Native.java        앱 JNI 선언
│   │   ├── RefreshJob.java    JobScheduler 1시간 주기 영속 받기
│   │   ├── GazetteWidget.java, WidgetService.java, WidgetOpenActivity.java
│   │   └── BackupActivity.java SAF 백업 내보내기·가져오기
│   ├── hosttest/              호스트 JVM JNI 테스트
│   └── res/                   아이콘·문자열·테마·위젯 레이아웃 리소스
├── scripts/
│   ├── build-apk.sh           NDK 크로스 빌드·패키징·정렬·서명(--check 지원)
│   ├── jni-host-test.sh       호스트 JVM JNI 실행 검사
│   └── android-smoke.sh       CI 전용 에뮬레이터 실행·화면·로그 저장
├── .github/                   CI, PR·이슈 템플릿
└── tests/fixtures/            소스별 응답 샘플
```

## 7. 의존성

`core`와 `cli`는 외부 크레이트 없이 유지한다. `app`(`gazette-app`)의 직접 의존성 예외는 다음과 같다.

| 크레이트 | 범위 | 직접 만들기 어려운 이유 |
|---|---|---|
| slint 1.19.x | 앱 화면 | 글꼴 렌더링·입력·IME·Android 액티비티 연결을 직접 만들기 어렵다. Android는 `backend-android-activity-06`의 Skia 렌더러를 쓰고 NDK r30이 필요하다. 데스크톱은 winit과 FemtoVG를 쓴다. |
| ureq 3 (`rustls`) | 앱 받기 | TLS를 직접 구현할 수 없다. 암호 제공자로 `ring`(NDK `clang`·`llvm-ar`로 빌드, CMake 필요한 `aws-lc-rs` 회피), 루트 인증서로 `webpki-roots`(Java 없이 동작)를 쓴다. |

- Slint는 Royalty-free 2.0으로 사용하며 설정 화면에 `AboutSlint`를 표시한다.
- 추가 직접 의존성은 없다. JNI 함수표는 `app/src/android.rs`에서 직접 호출한다. JSON·XML·텍스트 분석·순위·저장은 코어의 구현을 쓴다.
- Java 연결은 AndroidX·Gradle 없이 Android 프레임워크 API(`JobScheduler`, `AppWidgetProvider`, `RemoteViewsService`, SAF)와 내장 `org.json`만 쓴다. APK는 기존 SDK 도구 스크립트로 만든다.
- 기본 워크스페이스 멤버는 `core`·`cli`다. Mac에서 앱을 포함한 전체 fmt·clippy·test와 데스크톱 창 미리보기(`--smoke` 포함)를 확인한다.

## 8. 단계별 진행

각 단계는 완료 조건을 만족하고 커밋한 뒤 다음으로 넘어간다.

| 단계 | 내용 | 완료 조건 |
|---|---|---|
| 0 | 워크스페이스, AGENTS.md, .gitignore, GitHub 저장소·CI·템플릿·보호 규칙 | `cargo test` 통과, CI 빌드 성공(v0.5.0까지 iOS 타깃 빌드) |
| 1 | 수집: 소스 파서, 정규화, 저장, `gazette-cli fetch` | 소스별 고정 샘플 테스트 통과, 실제로 받은 항목이 터미널에 나온다 |
| 2 | 텍스트: 토큰화, TF-IDF, 중복 묶기, BM25 검색, TextRank, 태그 | 고정 데이터에서 같은 논문이 한 묶음이 되고, 검색 결과가 기대한 순서로 나온다 |
| 3 | 순위: 인기 백분위, 신선도, 키워드 관심도, MMR, `gazette-cli rank` | 상위 10개에 같은 출처가 5개를 넘지 않고 같은 소식 묶음이 두 번 나오지 않는다. 실제 데이터로 뽑은 오늘 목록을 직접 보고 납득한다(가중치 조정). |
| 4 | iOS 앱(완료, 6단계에서 Android 앱으로 대체하며 Swift 제거, `v0.5.0` 태그에 보관) | 시뮬레이터에서 오늘 목록이 뜨고 글이 열린다(완료) |
| 5 | 학습: 로지스틱 회귀, 즉시 반영, 탐색 슬롯, 떠오르는 키워드, `gazette-cli eval` | 합성 데이터에서 한 주제를 세 번 숨기면 그 주제 항목들의 평균 순위가 내려가는 것을 테스트로 확인한다 |
| 6 | Android 앱과 실기기: 1부(Java 앱·APK 빌드·서명·에뮬레이터, `v0.6.0`·`v0.6.1`), 2부(Rust Slint 화면·`ureq` 받기·최소 Java 연결·Mac 데스크톱 미리보기) | CI 에뮬레이터 실행 확인, 실제 폰에 설치해 일주일 사용(남은 일: 사용자 실기기 설치·사용) |
| 7 | 선택(종료): 홈 화면 위젯(오늘 상위 8개)·백업 파일 내보내기/가져오기 구현. Android 전환으로 iCloud 동기화·Mac 앱은 해당 없음(Slint 앱은 Mac 데스크톱 창으로 미리 보기 가능). EPUB 내보내기는 하지 않음. | 위젯·백업 구현과 미적용 항목 결정으로 7단계 종료 |

### 형상관리

- 저장소: `https://github.com/Damorisu/daily-gazette`. 규칙의 원본은 AGENTS.md다.
- 단계마다 마일스톤과 이슈를 하나씩 두고, `stage-<번호>-<이름>` 브랜치에서 일한 뒤 PR로 병합한다.
- CI(GitHub Actions): 네 작업을 돌린다. `fmt · clippy · test`는 Linux에서 기본 멤버(`core`·`cli`)의 `cargo fmt --all --check`·`clippy`·`cargo test`를 확인한다. `Android 빌드`는 PR마다 Android 타깃 `gazette-app` clippy와 `scripts/build-apk.sh`로 두 ABI APK를 만든다. `Android 에뮬레이터 (pixel_6)`·`(pixel_tablet)`는 폰·태블릿 기기 행렬로 `scripts/android-smoke.sh`를 돌려 API 35 에뮬레이터에서 `NativeActivity`를 실행해 화면(`today.png`)과 `logcat`을 아티팩트로 남기고 충돌 여부를 확인한다(v0.5.0까지는 macOS 러너의 `iOS 타깃 빌드`였다).
- `main`은 보호한다: PR로만 병합하고, CI 두 작업이 통과해야 한다. squash merge만 쓴다.
- 배포와 릴리스: 단계가 끝나면 `v0.<단계>.0` 태그와 GitHub Release를 만든다. 태그마다 GitHub Actions가 GitHub Secrets의 같은 키로 서명한 APK를 Release에 붙인다. 같은 키와 더 큰 `versionCode`로 덮어 설치하면 데이터가 유지된다. 폰에서는 Release에서 APK를 받아 설치하거나, Obtainium(PAT로 비공개 저장소 지원)으로 자동 업데이트한다. 다른 작성자로 커밋을 만드는 Dependabot은 쓰지 않는다.

## 9. 테스트

- 단위: 소스 파서(고정 샘플), JSON·날짜, MinHash의 Jaccard 추정 오차, BM25·TF-IDF의 손 계산 값, TextRank, 합성 데이터로 로지스틱 회귀 수렴, MMR.
- 순위 평가(`gazette-cli eval`, 5단계): 노출 날짜 앞 70%로 시작하고 뒤 30%의 날짜마다 그날 이전 이벤트로 학습한다. 그날 노출된 저장 항목을 예측 확률과 인기 점수로 각각 정렬한다. 상위 최대 10개 중 당일 열기·저장·더 비율과 날짜별 평균을 출력한다. 노출 날짜가 2일 미만이면 오류를 낸다.
- API(`core/src/api.rs`): Rust 테스트에서 연산 1~6, 보존 기간 정리와 저장 항목 유지, 잘못된 JSON·UTF-8·연산 코드 오류 응답을 확인한다.
- 앱 엔진 테스트(`cargo test -p gazette-app`): 백업 왕복·잘못된 백업·가져오기 중단 복구·동시 접근·로컬 HTTP 응답 변환을 검사한다. 가져오기는 기존 파일의 복구 기록을 먼저 원자 저장하고, 교체 실패나 다음 실행 때 복구한다. 완료하면 복구 기록을 지운다. JNI 호스트 검사는 앱의 실제 동적 라이브러리로 UTF-8·피드·행동·백업·오류 응답을 확인하며 Android 실행 검증은 CI에서 한다.
- Android 빌드 검사(`scripts/build-apk.sh --check`): NDK 없이 `aapt2`·`javac`·`d8`로 Java와 리소스를 검사한다.
- Android 에뮬레이터(`scripts/android-smoke.sh`): CI에서 APK를 설치해 실행하고 오늘 목록(`today.png`)과 첫 글 열기(`open.png`) 화면을 저장해 충돌 여부를 확인한다(v0.5.0까지는 iOS 시뮬레이터에서 확인했다).

## 10. 위험

- API 변경: Hugging Face API는 바뀔 수 있다. 소스마다 파서를 나누고, 파싱에 실패하면 그 회차만 건너뛰고 기존 항목은 유지한다.
- arXiv 분량: cs 분야는 하루 수백 편이다. 카테고리를 좁히고, 관심도 상위만 보여 준다.
- 콜드 스타트: 처음에는 학습 기록이 없으므로 키워드 BM25로 시작한다.
- 사이드로딩: 스토어 없이 APK를 직접 설치하므로 기기에서 "알 수 없는 앱 설치" 허용이 필요하며, 기기·OS 버전에 따라 보안 경고가 나올 수 있다.
- 서명 키 분실: Android는 같은 키로 서명한 APK만 데이터를 유지한 채 덮어 설치할 수 있다. 키를 잃어버리면 앱을 지우고 새로 설치해야 하므로 키와 비밀번호는 GitHub Secrets 외에 안전한 곳에 따로 백업하고, 앱 설정의 백업 내보내기·가져오기로 설정·행동 기록·저장한 항목을 보존한다.
- 백그라운드 제한: Android Doze 모드와 제조사별 배터리 절전 정책 때문에 `JobScheduler`의 1시간 주기 실행은 지연되거나 중단될 수 있다. 그래서 앱을 켤 때와 5분 이상 지나 돌아올 때 받는 것을 기본으로 하고, 소스별 최소 간격으로 요청 수를 제한한다.
- Slint Android 크기·입력·스크롤: Android의 Skia 렌더러와 C++ 런타임을 포함해 APK 크기가 Java 화면보다 커진다. Android 한글 조합 입력의 멀티바이트 커서나 고주사율 `ListView` 관성 스크롤 버벅임 같은 상류 이슈가 실기기에서 드러날 수 있으므로 실기기 사용으로 확인하고 필요 시 Slint 패치 버전을 올린다.
- Slint 라이선스 조건: Royalty-free 2.0 조건에 따라 설정 화면의 `AboutSlint` 표시를 유지한다.
- 번들 루트 인증서(`webpki-roots`): 시스템 인증서 저장소 대신 내장 루트를 쓰므로 사설 인증서 환경에서는 접속이 막힐 수 있고, 새 루트 인증서는 `ureq`·`webpki-roots` 갱신으로 반영한다.

## 11. 정해야 할 것

- 릴리스 서명 키는 `build/keys/`에 보관하고 GitHub Secrets에 등록한다. 별도 안전한 장소의 백업은 남아 있다.
- 폰 업데이트 방식: GitHub Release에서 APK를 직접 받아 설치할지, Obtainium(비공개 저장소면 PAT 설정)을 쓸지.
- 처음 쓸 arXiv 카테고리와 관심 키워드. 정하기 전에는 cs.CL·cs.LG·cs.AI로 시작한다.
- 로컬 NDK·rustup Android 타깃 설치 여부: 로컬에서는 `jni-host-test.sh`와 `build-apk.sh --check`만 돌리고 전체 APK 빌드·에뮬레이터 확인은 CI에 맡길지 정한다.
