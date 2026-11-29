# 작업 기록

## 2026-11-29

### 계획
- 처음 계획(EPUB을 만들어 이북 리더기로 발송)을 세웠다가, 사용자 요청으로 방향을 바꿨다. 지금 계획은 LLM 없이 알고리즘으로 순위를 매기는 iPhone 앱(Rust 코어 + SwiftUI)이다(PLAN.md).
- 조사(agy): 소스 API 주소, arXiv 이용 규정, Rust iOS 타깃 지원 등급, 무료 서명 기간. 검토(codex): 두 차례, 판단이 필요한 항목은 PLAN.md에 결정으로 반영했다.

### 0단계: 저장소와 도구
- Cargo 워크스페이스(`core`, `cli`), AGENTS.md, CI(GitHub Actions: fmt·clippy·test, iOS 타깃 빌드), PR·이슈 템플릿, Dependabot.
- 확인: 로컬 `cargo build`·`cargo test`·`cargo fmt --check`·`cargo clippy -D warnings` 통과.
- 남은 일: 이 Mac에는 Xcode와 rustup이 없어 iOS 타깃 빌드는 CI의 macOS 러너에서만 확인한다.
