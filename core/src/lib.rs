//! gazette-core: 논문·IT 뉴스·허깅페이스 소식을 모으고, 중복을 묶고, 순위를 매긴다.
//!
//! 네트워크는 호출하는 쪽(iOS의 URLSession, Mac CLI의 curl)이 맡고, 이 크레이트는
//! 받은 바이트를 해석해 항목으로 만들고 저장·정렬한다. 외부 크레이트는 쓰지 않는다.

/// 코어 버전.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
