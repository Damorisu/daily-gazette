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
- 검토(PR #12): 병합 항목의 소스별 중립 인기 0.5를 최댓값에 포함했다. CLI의 비유한·음수 가중치, 합 0·넘침, 범위 밖 λ를 거부했다. 옛 파일의 last_seen 병합·재저장, 극단 시각, 후보 4천 개의 MMR 호출 수 회귀 테스트를 더했다. MMR은 limit×후보 수의 유사도 계산만 한다.
- 확인: 단위 테스트 74개, 통합 테스트 20개(구간마다 소스 5개 이하, 같은 소식 중복 없음, 키워드가 맞는 항목을 끌어올림, 탭 필터), CLI 테스트 3개 통과. clippy·fmt 통과.
- 남은 일: 키워드가 비어 있어 관심도는 아직 모두 0.5다. 5단계에서 행동 학습으로 바꾼다. 4단계(iOS)에는 Xcode와 rustup이 필요하다.

### 4단계: iOS 앱 (#4)
- 코어: 사용자 행동 기록(`events.jsonl`, 노출은 하루 한 번), 탭별 피드(오늘·논문·모델·뉴스·저장함, 검색, 태그), 숨긴 항목 제외, 저장한 항목은 보존 기간이 지나도 유지, 분석 결과 캐시.
- C ABI(`core/src/ffi.rs`, `core/include/gazette.h`): 열기·닫기·받기 계획·응답 반영·피드·이벤트·설정. 모든 함수는 panic을 잡아 오류 JSON으로 돌려준다.
- iOS(`ios/`): SwiftUI 앱(탭 5개, 카드, 검색, 태그로 이동, 저장·숨기기 스와이프, 이런 것 더·덜, Safari 뷰, 설정), URLSession으로 받기(캐시 끔, 조건부 요청 그대로 전달), Xcode 프로젝트는 폴더 동기화 그룹으로 손으로 썼다.
- 빌드: `scripts/build-xcframework.sh`, CI의 macOS 러너에서 XCFramework·앱 빌드와 시뮬레이터 실행(`scripts/simulator-smoke.sh`)까지 한다. 화면은 CI 아티팩트 `simulator-screens`로 남는다.
- 확인: 테스트 107개 통과, CI에서 시뮬레이터 앱이 항목 230개를 받아 오늘 목록을 그리고(`today.png`) 첫 항목을 Safari 뷰로 열었다(`open.png`). 화면을 보고 모델 카드의 핵심 문장 자리에 태그 목록이 나오던 것을 고쳤다.
- 이 Mac: Xcode 27.2를 설치했지만 라이선스 동의 전이라 로컬에서는 Xcode 빌드와 시뮬레이터를 쓸 수 없다. rustup 설치는 권한 확인에서 막혀 사용자에게 넘겼다. 그동안 Rust는 Command Line Tools로 빌드했다.
- 검토(PR #13): iOS의 C ABI 응답 반영 뒤 보존 기간 정리가 빠진 것을 고쳤다. 304·NULL 본문·길이 0에서도 오래된 항목을 지우고 저장한 항목은 재시작 뒤에도 유지하는 회귀 테스트를 더했다. 로컬 fmt·clippy·테스트 108개 통과를 확인했다.

### 5단계: 학습 (#6)
- 코어: 이진 특징 해싱과 로지스틱 회귀 SGD를 구현했다. 이벤트를 시간순으로 한 번 재생하고 결과를 캐시한다. 받기·이벤트 기록·정리 때 캐시를 버린다. 명시 라벨 수로 키워드 관심도와 학습 확률을 섞는다.
- 순위: 최근 24시간의 숨기기·덜은 유사 항목 점수를 절반으로 하고 저장·더는 0.1을 더한다. 관심 기록이나 키워드가 있으면 10위마다 낮은 관심도의 인기 항목을 탐색으로 넣는다.
- 트렌드: Word 토큰의 게시 날짜별 항목 수와 지난 14일 평균으로 z를 계산한다. 오늘 피드에 최대 8개를 넣는다.
- CLI: `mark`, `trend`, `eval`을 더했다. 평가는 노출 날짜 앞 70% 이후를 날짜별로 재생해 학습 확률과 인기 기준선의 precision@10 및 평균을 출력한다.
- iOS: 떠오르는 키워드를 누르면 검색하고 탐색 카드에 표시를 붙인다. 옛 카드 응답의 exploration은 false로 읽는다.
- 확인: 지정한 Command Line Tools 환경에서 테스트 115개(새 합성 테스트 7개), fmt·clippy 통과. 세 번 숨긴 주제의 평균 순위 하락, 라벨·노출 규칙, 학습 확률, 즉시 보정, 탐색, 트렌드 z와 평가 범위를 확인했다. 외부 크레이트·주석·unsafe를 추가하지 않았다.
- 실제 데이터로 확인(claude): GGUF 모델 셋에 "덜"을 누르자 상위 8개에서 GGUF 모델 두 개가 바로 빠졌다. 떠오르는 키워드가 "있음·같은·에서" 같은 기능어였다. 조사만으로 된 어절을 버리고 한국어 불용어와 `gn`·`hn`을 더했다. GeekNews 제목의 `&amp;`(이중 이스케이프)를 풀었다. 테스트 117개.
- 남은 일: Swift 빌드와 시뮬레이터 확인은 CI에서 한다. 평가의 인기 기준선은 저장된 현재 신호를 쓴다. 평가에는 노출 기록이 이틀 이상 필요하다.

- 검토: 즉시 보정의 항목 조회를 해시 색인으로 바꾸고 같은 항목의 반복 행동을 합쳤다. 후보×이벤트×항목 선형 검색을 없앴다. Atom 제목 회귀 샘플을 `atom_title_handmade.xml`로 옮겼다.
- 검토: 탐색 슬롯을 설계의 10·20·30위로 제한하고 40·50위 회귀 검사를 더했다. 학습 재생 중 항목별 특징을 한 번만 계산한다.

## 2026-11-30

### Android 전환: Rust JNI 연결
- API·JNI 모듈과 cdylib을 연결하고 C ABI·헤더·iOS 앱·XCFramework 및 시뮬레이터 스크립트를 제거했다. JNI 호스트 검사와 경계 설계를 문서에 반영했다.
- 확인: fmt --check·clippy -D warnings·워크스페이스 테스트 118개와 macOS JDK 21 JNI 호스트 검사를 통과했다. 주석과 외부 크레이트를 추가하지 않았다.
- 남은 일: Linux에서 호스트 스크립트 실행을 확인한다. Android 앱과 CI 전환은 다른 작업자가 맡는다. xcrun이 샌드박스 캐시·파일 감시 경고를 출력하지만 검사는 통과했다.

### Android 앱과 APK 스크립트
- Java 프레임워크 API로 탭·검색·태그·카드 행동·설정·백그라운드 받기를 만들었다. 코어 호출은 단일 스레드로 줄 세우고 네트워크는 별도 스레드에서 받는다.
- APK 빌드와 CI 전용 에뮬레이터 smoke 스크립트를 만들었다. PLAN.md 5장에 Android 화면과 실행 방식을 적었다.
- 확인: Android SDK 36.1에서 build-apk.sh --check의 aapt2·javac·d8과 두 스크립트의 sh -n 검사를 통과했다. onBackPressed deprecated 경고 1개가 있다. 주석과 외부 라이브러리를 추가하지 않았다.
- 남은 일: NDK 환경에서 두 ABI APK 빌드·서명을 확인하고 CI에서 today.png·open.png를 확인한다. 로컬 smoke는 실행하지 않았다.

### 6단계 1부: Android 전환 (#7)
- 2026-11-30: 트렌드에서 메타데이터·카테고리 토큰을 제외하고 회귀 테스트를 추가했다. Rust·JNI·CI와 새 화면을 확인해 v0.6.1로 배포한다.
- 전환: 무료 Apple ID 7일 재설치 제한과 웹 CORS 제약을 피하기 위해 iOS 앱에서 Android 앱(APK)으로 전환했다. iOS 앱과 C ABI·XCFramework·시뮬레이터 스크립트를 제거했다(iOS 앱은 `v0.5.0` 태그에 남아 있다).
- 코어·JNI: `core/`를 `rlib`과 `cdylib`으로 빌드하고, 안전한 `core/src/api.rs`(연산 1~6)와 `core/src/jni.rs`(`Core.open/close/call`, 유일한 `unsafe`)로 바이트 배열(UTF-8 JSON)만 주고받는다.
- 앱·빌드: Java와 Android 프레임워크 API(`HttpURLConnection`, `org.json`, `JobScheduler`)만으로 탭 5개·검색·떠오르는 키워드·카드·설정·백그라운드 받기를 구현하고 `scripts/build-apk.sh`, `scripts/jni-host-test.sh`, `scripts/android-smoke.sh`를 두었다.
- 문서: `PLAN.md` 전체를 Android 전환·JNI 경계·APK 빌드·Release 서명 배포·6단계 완료 조건에 맞게 고쳤다.
- 확인: 테스트 118개, JNI 호스트 테스트(macOS), build-apk --check 통과. CI에서 두 ABI NDK 빌드·서명·API 35 에뮬레이터 실행을 확인했다.
- 남은 일: 실제 폰 설치와 일주일 사용, 키의 별도 안전한 백업.

- CI·배포: Android 빌드와 API 35 에뮬레이터 작업, Release 서명 APK 첨부를 구성했다. 릴리스 versionCode는 워크플로별 실행 번호 충돌을 피하도록 빌드 스크립트의 분 단위 시각을 쓴다. 키는 무시된 build/keys/와 GitHub Secrets에 보관한다.
- 검토: JNI 응답 배열 생성·쓰기 예외를 확인하고 지운다. 에뮬레이터 검사는 실제 카드와 외부 Chrome 실행을 확인하고 실패 때도 logcat을 보존한다. 삭제된 iOS 빌드·시뮬레이터 스크립트는 scripts 묶음에 넣었다.
- CI 수정 1회: API 35 실행에서 JobScheduler 연결 조건에 필요한 ACCESS_NETWORK_STATE 누락으로 시작이 실패했다. Manifest 권한 한 줄을 추가했다. APK 빌드와 Rust 검사는 통과했다.
- CI 수정 2회: 앱 시작은 성공했지만 Pixel Launcher 응답 없음 대화상자가 UI 검사를 가렸다. 부팅 안정화·애니메이션 끄기·런처 종료와 720×1280 화면 설정, 실패 화면 보존을 추가했다.
- 최종 화면 검토: CI 세 작업이 통과했다. JSON null이 카드 핵심 문장·오류 상태에 문자열로 보이던 것을 빈 값으로 처리하고 Chrome 알림 안내를 닫은 뒤 원문 화면을 찍도록 고쳤다.

### 2026-11-30 코어 샘플·트렌드 정리
- 실제 arXiv RSS 8편으로 테스트를 전환하고 손 샘플을 삭제했다. 신규·교차 등록 6편의 메타데이터와 초록, 교체 제외를 확인했다. LayoutRecall 묶음은 HF 샘플과 합성 항목으로 유지했다.
- 트렌드는 제목만 세고 비교 기간에 항목이 있는 날짜가 3일 미만이면 비운다. PLAN.md 3.7과 회귀 테스트를 고쳤다.
- 확인: fmt 검사, clippy 경고 없음, 워크스페이스 테스트 119개, JNI 호스트 테스트 통과. 주석과 외부 의존성을 추가하지 않았다.
- 남은 일: 없다.

### 2026-12-01 Slint Rust 앱 전환
- `app/`에 전역 엔진·ureq 병렬 받기·백업·Slint 화면·데스크톱 미리보기·직접 JNI 연결을 추가했다. 코어의 JNI와 cdylib을 앱으로 옮겼다.
- AGENTS.md와 PLAN.md에 구조·명령·의존성 예외와 라이선스 표시를 반영했다. Java·매니페스트·리소스와 APK 빌드 스크립트는 수정하지 않았다.
- 확인: 전체 fmt 검사 통과. 코어·CLI 분리 작업공간의 clippy와 기존 테스트 119개, 네트워크 부분을 제외한 엔진 백업·동시 접근 분리 테스트 2개가 통과했다.
- 남은 일: crates.io DNS 실패로 앱 의존성을 받지 못했다. Cargo.lock 갱신, 앱 포함 clippy·전체 테스트·데스크톱 빌드·3초 실행과 UI 컴파일 검증이 남았다. Android 타깃은 빌드하지 않았다.

## 2026-12-01

### 6단계 2부·7단계: Rust 화면, 위젯, 백업
- 한 일:
  - 사용자 요청("안드로이드도 가능하면 Rust로 바꾸고 Swift는 아예 없애라")에 따라 Android 화면과 네트워크 받기를 Java에서 Rust(`app/`, `gazette-app` → `libgazette.so`)로 바꿨다. Swift 코드는 저장소에 남아 있지 않다(iOS 앱은 `v0.5.0` 태그에만 보관).
  - `app/`: Slint 1.19.x(`backend-android-activity-06`, `renderer-femtovg`, Royalty-free 2.0 표시용 `AboutSlint`) 화면, `ureq` 3 + `rustls`(`ring`·`webpki-roots`) 병렬 받기, 프로세스 전역 엔진, 백업 파일 내보내기·가져오기, Mac 데스크톱 미리보기(`cargo run -p gazette-app -- --data <폴더>`), 직접 JNI 경계(`app/src/android.rs`, 유일한 `unsafe`)를 구성했다. `core/`와 `cli/`는 외부 크레이트 없이 유지했다.
  - `android/`·스크립트·CI: `NativeActivity` 매니페스트와 최소 Java 연결(`Native`, `RefreshJob`, `GazetteWidget`, `WidgetService`, `WidgetOpenActivity`, `BackupActivity`)로 홈 화면 위젯(오늘 상위 8개)과 SAF 백업을 붙이고, APK 빌드·에뮬레이터·CI/릴리스 구성을 `libgazette.so`와 `NativeActivity` 기준으로 고쳤다.
  - 코어·문서: 떠오르는 키워드는 제목 기준·비교 기간 기록 3일 이상일 때만 표시한다. `README.md`와 `PLAN.md`(0·1·5·6·7·8·10장)를 새 구조와 의존성에 맞게 고쳤고, 7단계(선택)는 위젯·백업 구현, iCloud·Mac 앱 해당 없음, EPUB 내보내기 미진행으로 닫았다.
- 확인: 로컬 fmt·clippy와 워크스페이스 테스트, 새 앱 라이브러리 JNI 호스트 검사와 가져오기 중단 복구 테스트를 통과했다. CI 실행 `46476038468`에서 `fmt · clippy · test`, `Android 빌드`, `Android 에뮬레이터`가 모두 통과했다. 두 ABI APK 빌드·서명·JNI 호스트 검사와 API 35 실행을 확인했고, `android-screens/today.png`에서 Slint가 그린 실제 스페이스·모델·뉴스 카드와 한국어 탭을 확인했다. 에뮬레이터 받기 오류는 0곳이다. Android C++ 런타임 링크·동봉과 미해결 심볼 검사를 추가하고 Skia 0.157에 필요한 NDK r30을 CI·릴리스에 고정했다. 앞선 ARM64 JNI 문자 ABI·중첩 unsafe 경고·Ubuntu 호스트 라이브러리 누락도 고쳤다.
- 남은 일: 6단계 완료 조건인 사용자 실기기 설치와 일주일 사용, 릴리스 서명 키의 별도 안전한 백업.

- 추가 검토: 공유 libc++ 링크·동봉을 유지하고 `llvm-readelf -d`와 `llvm-nm -D --undefined-only` 결과를 ABI별로 저장한다. `__ndk1` 미해결 심볼에 공유 런타임 NEEDED가 없으면 APK 빌드를 중단한다.

### 1.0 배포 전 Android 표시·런타임 보완

- 신호 라벨을 추천·좋아요로 바꿔 Android 글꼴의 네모 표시를 없앴다. Android C++ 런타임 의존성 검사 보완을 함께 반영한다.
- 확인: 앞선 CI 세 작업과 에뮬레이터의 Slint 화면·실제 데이터 표시를 확인했다. 이번 변경의 CI는 PR에서 확인한다.
- 남은 일: 보완 PR 병합 뒤 v1.0.0 서명 APK와 화면을 릴리스에 첨부한다.

- 2026-12-01: README를 스크린샷·구조 중심으로 다시 쓰고 MIT LICENSE와 단일 기여자 규칙을 추가했다. Dependabot을 제거했다. 문서·이미지 경로와 diff를 확인했으며 CI 결과는 PR에서 확인한다.

### 2026-12-01 화면 넘침 수정
- 안전 영역 여백과 칩 전체 표시 조건·잘라내기를 적용하고 칩 줄을 왼쪽에 붙였다. 목록 스크롤 막대를 숨기고 저장 표시는 `[저장]`으로 바꿨다. README를 영어로 옮겼다.
- 창 크기를 고정 460x820에서 선호 크기로 바꿔 고밀도 화면(411dp 폭)에서 오른쪽·아래가 잘리지 않게 했다.
- CI 에뮬레이터를 Pixel 6(1080x2400·밀도 420) AVD로 바꾸고 상태 표시줄 데모 모드(09:00, 배터리·신호 가득, 알림 없음)는 앱 실행 뒤에 켠다. README Android 이미지는 CI 화면에서 상태 표시줄·제스처 막대를 잘라 내고 가로 720px로 줄였다.
- 확인: fmt·전체 clippy 통과, 전체 테스트 125개 통과(Mac). Mac 미리보기 화면에서 잘림·겹침 없음을 확인했다.

### 2026-12-01 에뮬레이터 작업 멈춤 수정
- 앱 실행 뒤 상태 표시줄 데모 모드 명령(`am broadcast`)에서 에뮬레이터 작업이 20분 동안 멈춰 취소됐다. README 이미지는 상태 표시줄을 잘라 쓰므로 데모 모드를 뺐다.
- 확인: PR CI의 "Android 에뮬레이터" 작업 통과로 확인한다.

### 2026-12-01 README 언어 규칙
- AGENTS.md에 `README.md`만 영어로 쓴다는 규칙을 더했다.
- 기여자: API·기여자 그래프는 Damorisu만이다. 첫 화면 사이드바는 옛 캐시(@claude, @dependabot[bot])가 남아 기본 브랜치 이름 바꿨다 되돌리기로도 바뀌지 않았다. 보호 규칙은 원래대로 확인했다.
- 확인: PR CI 통과로 확인한다.
