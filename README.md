# Daily Gazette

논문·IT 뉴스·허깅페이스 소식을 LLM 없이 알고리즘으로 모아 순위를 매겨 보여 주는 개인용 Android 앱이다. Rust 코어와 Slint 화면으로 만들며, 같은 화면을 Mac 데스크톱 창에서도 미리 볼 수 있다.

## 기능

- **소스**: arXiv(기본 `cs.CL`·`cs.LG`·`cs.AI`), Hugging Face Daily Papers·트렌딩 모델·스페이스, Hacker News, GeekNews, Hugging Face 블로그와 설정에서 직접 넣는 RSS·Atom 피드를 받는다.
- **탭 5개**: 오늘(전체 순위), 논문, 모델, 뉴스(블로그 글 포함), 저장함으로 나누어 본다.
- **검색**: 역색인과 BM25로 저장된 항목을 앱 안에서 바로 찾는다.
- **같은 소식 묶기**: arXiv id나 정규화 URL이 같은 항목은 하나로 합치고, 제목이 비슷한 항목은 MinHash·LSH와 Jaccard 검증으로 묶어 한 카드로 보여 준다.
- **태그와 핵심 문장**: TF-IDF로 항목별 태그를 붙여 같은 태그 목록으로 이동할 수 있고, TextRank로 초록·본문에서 1~2문장을 뽑아 카드에 보여 준다.
- **떠오르는 키워드**: 제목 토큰을 기준으로 최근 24시간과 지난 14일 평균의 z-점수를 계산해 급증한 키워드를 오늘 탭 위에 칩으로 보여 주며, 누르면 그 키워드로 검색한다. 비교 기간에 기록이 있는 날짜가 3일 이상일 때만 표시한다.
- **행동 학습과 즉시 반영**: 열기·저장·숨기기·"이런 것 더/덜"·노출 기록을 로지스틱 회귀로 학습해 관심도를 조정하고, 최근 24시간의 저장·더·숨기기·덜 행동은 비슷한 항목 점수에 즉시 반영한다.
- **탐색 칸**: 관심 기록이나 키워드가 있을 때 10·20·30위에 평소 관심 밖의 인기 항목을 탐색 카드로 넣는다.
- **자동 받기**: `JobScheduler`(`RefreshJob`)로 네트워크가 연결된 상태에서 3시간마다 백그라운드로 받고, 앱을 열거나 돌아올 때 마지막 받기 이후 30분이 지났으면 갱신한다.
- **홈 화면 위젯**: 오늘 상위 8개 항목을 홈 화면 위젯에서 바로 보고 누르면 외부 브라우저로 원문을 연다.
- **데이터 백업·복원**: 설정에서 설정·행동 기록·저장한 항목을 JSON 파일로 내보내고 다시 가져올 수 있다. 서명 키를 잃어 앱을 다시 설치할 때도 데이터를 보존한다.
- **데스크톱 미리보기**: Mac에서 같은 Slint 화면을 데스크톱 창으로 실행해 에뮬레이터보다 가볍게 확인할 수 있다.

## 설치

Android 8.0(API 26) 이상에서 동작한다.

1. [Releases](https://github.com/Damorisu/daily-gazette/releases)에서 최신 `gazette.apk`를 받는다.
2. 기기 설정에서 해당 앱의 "출처를 알 수 없는 앱 설치"를 허용한다.
3. 받은 `gazette.apk`를 열어 설치한다.

업데이트는 새 릴리스의 `gazette.apk`를 덮어 설치한다. 같은 키와 더 큰 `versionCode`로 서명되므로 저장한 항목과 학습 기록, 설정이 유지된다. 서명 키를 잃어 앱을 지우고 다시 설치해야 할 때는 설정의 백업 내보내기·가져오기로 데이터를 옮길 수 있다. Obtainium을 쓰면 GitHub Releases에서 자동으로 업데이트할 수 있으며, 비공개 저장소라면 읽기 전용 GitHub PAT를 함께 넣는다.

처음 설치하면 행동 학습 기록이 없으므로 키워드 매칭(BM25)으로 순위를 계산한다. 설정 화면에서 관심 키워드와 arXiv 카테고리를 먼저 넣는다.

## 구조

Rust 코어와 Rust(Slint) 앱이 화면·네트워크 받기·저장을 맡고, Android가 Java 클래스를 요구하는 부분만 작은 Java 코드로 연결한다. Swift 코드는 저장소에 남아 있지 않다.

- **Rust 코어(`core/`)**: 외부 크레이트 없이 표준 라이브러리만으로 수집 계획, 파싱, 정규화, 중복 묶기, 텍스트 분석, 순위·학습, 파일 저장을 구현한다(`rlib`). 네트워크 코드는 넣지 않고 받은 바이트만 해석한다.
- **Rust 앱(`app/`)**: 패키지 이름은 `gazette-app`, 라이브러리 이름은 `gazette`(`libgazette.so`)다. Slint 화면, `ureq` 3 + `rustls` 병렬 HTTP 받기, 프로세스 전역 엔진, 백업 내보내기·가져오기, Mac 데스크톱 미리보기를 담는다. JNI 내보내기와 Java 호출의 `unsafe`는 `app/src/android.rs`에만 둔다.
- **Android 연결(`android/`)**: AndroidX와 Gradle 없이 `NativeActivity` 매니페스트와 Android가 Java 클래스를 요구하는 최소 구성요소만 둔다. `Native`(JNI 선언), `RefreshJob`(3시간 주기 `JobService`), `GazetteWidget`·`WidgetService`·`WidgetOpenActivity`(홈 화면 위젯), `BackupActivity`(SAF 파일 선택기)로 구성한다.
- **CLI(`cli/`)**: 외부 크레이트 없이 macOS `curl`로 소스를 받아 터미널에서 수집·순위·검색·트렌드·평가를 확인한다.

| 경로 | 역할 |
|---|---|
| `core/` | Rust 코어 라이브러리(`rlib`, 무의존), 소스 파서, 텍스트·순위·학습 알고리즘, JSON API(`api.rs`) |
| `app/` | Rust 앱(`gazette-app`, `libgazette.so`), Slint 화면(`ui/main.slint`), `ureq` 받기, 프로세스 전역 엔진, JNI 경계(`android.rs`), 데스크톱 미리보기(`main.rs`) |
| `android/` | `NativeActivity` 매니페스트, 최소 Java 연결(`Native`, `RefreshJob`, `GazetteWidget`, `WidgetService`, `WidgetOpenActivity`, `BackupActivity`), 리소스(AndroidX·Gradle 없음) |
| `cli/` | macOS `curl`로 소스를 받아 터미널에서 확인하는 무의존 CLI(`gazette-cli`) |
| `scripts/` | APK 빌드(`build-apk.sh`), 호스트 JNI 검사(`jni-host-test.sh`), CI 에뮬레이터 실행(`android-smoke.sh`) |
| `tests/fixtures/` | 단위·통합 테스트용 소스별 응답 샘플 |
| `.github/` | GitHub Actions CI·릴리스 워크플로, PR·이슈 템플릿, Dependabot 설정 |

자세한 설계와 알고리즘은 [PLAN.md](PLAN.md)에 적혀 있다.

## 의존성

`core`와 `cli`는 외부 크레이트 없이 표준 라이브러리만 쓴다. `app`은 직접 만들기 어려운 두 크레이트만 직접 의존한다.

| 크레이트 | 용도 | 직접 만들기 어려운 이유 |
|---|---|---|
| `slint` 1.19.x | 앱 화면 | 글꼴 렌더링·입력·IME·Android 액티비티 연결을 직접 만들기 어렵다. Android는 `backend-android-activity-06`의 Skia 렌더러를 쓰고 NDK r30이 필요하다. 데스크톱은 winit과 FemtoVG를 쓴다. |
| `ureq` 3 (`rustls`) | 앱 받기 | TLS를 직접 구현할 수 없다. 암호 제공자로 `ring`, 루트 인증서로 `webpki-roots`를 쓴다. |

- Slint는 Royalty-free 2.0 라이선스로 쓰며 설정 화면에 `AboutSlint`를 표시한다.
- Android 연결 코드는 AndroidX·Gradle 없이 Android 프레임워크 API와 내장 `org.json`만 쓴다.

## 개발

### 필요한 도구

- `rustup`: 안정 툴체인(`rustfmt`, `clippy`). 전체 APK 빌드 시 `aarch64-linux-android`, `x86_64-linux-android` 타깃이 필요하다.
- Android SDK·NDK: `build-tools`(`aapt2`, `d8`, `zipalign`, `apksigner`)와 Android 플랫폼이 필요하다. NDK r30은 전체 APK 빌드에만 필요하며 `--check`는 NDK 없이 실행한다.
- JDK 17 이상: Android Java 연결 컴파일(`javac --release 17`)과 Slint Android Java 도우미 빌드에 쓴다.

### 명령

Rust 검사(Linux 기본 워크스페이스 멤버는 `core`·`cli`이며, GUI 라이브러리가 있는 Mac에서 앱을 포함한 전체 검사를 한다):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p gazette-app
```

Mac 데스크톱 미리보기(에뮬레이터보다 가볍게 같은 Slint 화면을 실행한다):

```sh
cargo run -p gazette-app -- --data data
cargo run -p gazette-app -- --data data --smoke
```

APK 검사와 전체 빌드:

```sh
scripts/build-apk.sh --check
scripts/build-apk.sh
```

터미널 CLI(기본 데이터 폴더 `data`):

```sh
cargo run -p gazette-cli -- --data data fetch
cargo run -p gazette-cli -- --data data rank --explain
cargo run -p gazette-cli -- --data data search <질의>
cargo run -p gazette-cli -- --data data trend
cargo run -p gazette-cli -- --data data eval
```

### CI와 릴리스

- **CI(`.github/workflows/ci.yml`)**: Linux(Ubuntu)에서 `fmt · clippy · test`, `Android 빌드`(Android 타깃 `gazette-app` clippy와 두 ABI APK 빌드), `Android 에뮬레이터`(API 35 에뮬레이터에서 `NativeActivity` 실행과 화면·로그 저장) 세 작업을 실행한다.
- **릴리스(`.github/workflows/release.yml`)**: 태그로 GitHub Release를 게시하면 GitHub Secrets의 키로 서명한 `gazette.apk`를 자동으로 빌드해 Release에 첨부한다.
- **서명 키**: 릴리스 서명 키(`gazette.keystore`)와 비밀번호는 저장소에 올리지 않고 저장소 밖(`.gitignore`로 제외된 `build/keys/`, GitHub Secrets, 별도 안전한 백업)에 보관한다.

## 역사

처음에는 소식을 모아 EPUB 뉴스레터로 만들어 이북 리더기에 보내는 계획을 세웠다가, 방향을 바꿔 Rust 코어와 SwiftUI 기반 iOS 앱을 `v0.5.0`까지 만들었다. 무료 Apple 계정의 7일마다 재설치해야 하는 제한과 웹 앱의 CORS 제약을 피하기 위해 Android 앱(APK)으로 전환하면서 Swift 코드를 모두 없앴다(iOS 앱은 `v0.5.0` 태그에만 남아 있다). 초기 Android 버전(`v0.6.0`·`v0.6.1`)은 Java 화면으로 만들었고, 이후 사용자 요청에 따라 화면과 네트워크 받기까지 Rust(Slint·ureq)로 바꾸고 위젯과 백업을 추가했다.

## 규칙

`core`·`cli` 외부 크레이트 금지(앱은 `slint`·`ureq`만 예외), 주석 금지, JNI 경계(`app/src/android.rs`) 외 `unsafe` 금지, 코어 내 네트워크 코드 금지, PR과 CI 통과 후 병합, 설계 변경 시 문서 갱신 규칙을 따르며 전문은 [AGENTS.md](AGENTS.md)에 있다.
