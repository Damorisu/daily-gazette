# Daily Gazette

[![CI](https://github.com/Damorisu/daily-gazette/actions/workflows/ci.yml/badge.svg)](https://github.com/Damorisu/daily-gazette/actions/workflows/ci.yml)

논문·IT 뉴스·허깅페이스 소식을 LLM 없이 알고리즘으로 모아 순위를 매겨 보여 주는 개인용 Android 앱이다.

| Android | Mac 미리보기 |
| :---: | :---: |
| <img src="docs/images/android.png" width="300" alt="Android 화면"> | <img src="docs/images/desktop.png" width="300" alt="Mac 미리보기 화면"> |
| 오늘 탭(밝은 모드): 떠오르는 키워드와 같은 소식 묶음 | 같은 Slint 화면의 데스크톱 창(밤 모드) |

## 무엇을 하나

- **소스 수집**: arXiv, Hugging Face 논문·모델·스페이스, Hacker News, GeekNews, RSS·Atom 피드를 모은다.
- **같은 소식 묶기·태그·핵심 문장**: arXiv ID·URL과 제목 유사도(MinHash·LSH)로 같은 소식을 묶고, TF-IDF 태그와 TextRank 핵심 문장을 붙인다.
- **행동 기반 관심도와 다양한 순위**: LLM 없이 열기·저장·숨기기·더/덜 행동에서 로지스틱 회귀로 관심도를 배우고, 인기·신선도·MMR 다양성과 탐색 칸으로 순위를 매긴다.
- **떠오르는 키워드·검색**: 최근 24시간과 지난 14일을 비교해 떠오르는 키워드를 보여 주고, 역색인·BM25로 저장된 항목을 바로 검색한다.
- **위젯·자동 받기·백업**: 오늘 상위 8개를 보여 주는 홈 화면 위젯, 3시간 주기 자동 받기(`RefreshJob`), JSON 백업 내보내기·가져오기를 지원한다.

## 아키텍처

```mermaid
flowchart TD
    SRC["소스 (인터넷)"] -->|ureq 받기| ENG["app 엔진 (Rust · 전역 엔진)"]
    ENG --> CORE["core (파싱·중복 묶기·순위·학습·저장 · 외부 크레이트 없음)"]
    CORE --> UI["Slint 화면 (Rust)"]
    CORE <--> STORE[("앱 폴더 (jsonl·json)")]

    subgraph ANDROID["Android 연결"]
        JAVA["Java 연결 (RefreshJob·Widget·Backup)"]
        NA["NativeActivity"]
    end

    JAVA -->|JNI| ENG
    NA -->|libgazette.so 실행| UI
```

## 구성

| 경로 | 하는 일 |
| --- | --- |
| `core/` | 외부 크레이트 없는 Rust 코어. 수집 계획, 파싱, 중복 묶기, 텍스트 분석, 순위·학습, 저장, JSON API |
| `app/` | Rust 앱(`libgazette.so`). Slint 화면, `ureq` 병렬 받기, 전역 엔진, JNI 경계, Mac 데스크톱 미리보기 |
| `android/` | AndroidX·Gradle 없는 최소 Android 연결. `NativeActivity` 매니페스트, `RefreshJob`, 홈 화면 위젯, SAF 백업 |
| `cli/` | 외부 크레이트 없이 `curl`로 받아 순위·검색·트렌드·평가를 확인하는 Mac용 CLI(`gazette-cli`) |
| `scripts/` | APK 크로스 빌드·패키징·서명(`build-apk.sh`), 호스트 JNI 검사(`jni-host-test.sh`), CI 에뮬레이터 실행(`android-smoke.sh`) |

## 설치

Android 8.0(API 26) 이상에서 동작한다. [Releases](https://github.com/Damorisu/daily-gazette/releases)에서 `gazette.apk`를 받아 출처를 알 수 없는 앱 설치를 허용한 뒤 설치한다.

업데이트는 새 `gazette.apk`를 덮어 설치하며 저장한 항목·학습 기록·설정이 유지된다.

## 빌드

필요한 도구: `rustup`, Android SDK·NDK, JDK 17+. 아래는 차례대로 테스트, Mac 미리보기, APK 빌드, CLI 순위 확인 명령이다.

```sh
cargo test --workspace
cargo run -p gazette-app -- --data data
scripts/build-apk.sh
cargo run -p gazette-cli -- --data data rank
```

## 라이선스

[MIT 라이선스](LICENSE)를 따른다.

화면은 Slint를 Royalty-free 라이선스로 사용하며 앱 설정 화면에 표시한다.
