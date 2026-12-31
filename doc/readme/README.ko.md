# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | **한국어**

**Claude Code, Codex, agy를 Pure Rust 작은 창 하나에서.** 창을 닫아도 일은 계속됩니다 — Linux와 Windows 11 지원.

![Lico](../assets/lico-demo.gif)

## 시작하기

[Releases](https://github.com/abysslover/lico/releases)에서 Linux용 바이너리를 받거나 Linux/Windows 11에서 직접 빌드([Lico 소개](../about.md#build))한 뒤 실행하세요:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

**+** 를 누르고 에이전트를 고른 뒤 글을 쓰면 됩니다. 프로바이더 CLI가 없어도 홈 폴더에 바로 설치할 수 있고, 상단 버튼 한 번으로 영어/한국어 UI를 전환할 수 있습니다.

## 에이전트끼리 묻고 협업하기

`@` 뒤에 이름을 쓰세요. 전용 **Relay** 탭에서 주고받은 대화를 바로 볼 수 있고, 사용자 승인 기반 **Broadcast** / **Fleet** 제어로 여러 세션을 한 번에 일시정지, 갱신, 재개할 수 있습니다.

![에이전트끼리 묻고 협업하기](../assets/call.gif)

## 대시보드에서 결정하기 — 자리를 비워도 자동 모드로 계속 진행

결정이 필요한 에이전트는 장단점과 추천안이 담긴 카드를 **대시보드**에 올립니다. 자리를 비울 때 **자동(Automatic)** 모드를 켜면 추천안을 선택해 작업을 이어가며, 수동/자동 추이를 그래프로 추적하고 나중에 언제든 결정을 바꿀 수 있습니다.

![대시보드에서 결정하기 — 자리를 비워도 자동 모드로 계속 진행](../assets/card.gif)

## 예전 대화 즉시 찾기

전용 **Search** 탭을 열고 단어를 입력하세요. 로컬 실시간 인덱스가 메인 대화, 에이전트 간 호출, 서브에이전트 기록까지 즉시 찾아 주며 프로바이더 로그가 만료되어도 검색됩니다.

![예전 대화 즉시 찾기](../assets/search.gif)

## 사용량 한눈에 보기

Claude, Codex, agy의 일/주/월 토큰 사용량과 캐시 비율을 로컬 화면 하나에서 확인하세요.

![사용량 한눈에 보기](../assets/usage.png)

## 장기 작업을 위한 핵심 기능

- **무손실 새 컨텍스트 전환**: 대화가 길어져도 압축 없이 새 컨텍스트로 이어가며 백그라운드 작업, 스웜, 대기 메시지를 유지합니다.
- **온디맨드 음성 받아쓰기(Voice)**: 툴바 전화기 아이콘을 켜 로컬 STT를 입력창에 실시간 스트리밍합니다(`[voice]` 발화 클래스 + 핸즈프리 `send`/`clear`/`undo` 명령, 유휴 RSS 0).
- **내장 로컬 카탈로그**: 별도 설정 없이 `lico catalog list` / `find`로 등록 프로젝트와 선택 스캔 루트를 즉시 검색합니다(`~/.config/lico/catalog.json` 외부 연동 지원).
- **원본 이미지 첨부**: PNG, JPEG, WebP, GIF를 붙여넣기/드래그하면 인라인 토큰과 호버 썸네일로 바로 전달됩니다.
- **로컬 모델**: 이 컴퓨터나 SSH 원격 서버의 Ollama/OpenAI 호환 서버를 자동으로 찾아 연결합니다.
- **OS 키링 전용 보안**: 평문 토큰 저장 없이 계정별로 선택한 키링 항목(`gh` 호스트 측 자동 갱신 포함)만 안전하게 공유합니다.

## 스크립트에서 쓰기

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## 더 보기

| 하고 싶은 일 | 읽을 문서 |
|---|---|
| 모든 화면 익히기 | [사용 안내](../manual_end_to_end.md) |
| Lico가 내 계정으로 하는 일과 하지 않는 일 | [Lico 소개](../about.md) |
| 직접 빌드하기 (Linux / Windows 11) | [Lico 소개](../about.md#build) |
| 바뀐 점 보기 | [변경 이력](../../CHANGELOG.md) |
| 돕기 | [기여 안내](../../CONTRIBUTING.md) / [후원](https://github.com/sponsors/abysslover) |

Lico는 `tmux`가 `bash`를 띄우듯 각 회사의 프로그램을 고치지 않고 그대로 실행합니다. 사용 한도나 약관을 우회하지 않습니다.

[MIT](../../LICENSE). 독립 프로젝트입니다. 회사 이름은 연동 대상을 가리킬 뿐, 보증을 뜻하지 않습니다.
