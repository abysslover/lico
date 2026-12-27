# Lico (Lightweight Interface for CLI Orchestration)

[English](README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | **한국어**

에이전트 워크플로를 위한 초경량 네이티브 데스크톱 워크벤치 (`v0.10.99`)

**Lico**는 Claude Code, Codex, `agy` 등 여러 폴더/계정/원격 머신에 흩어져 장기 실행되는 커맨드라인 코딩 에이전트들을 하나의 창에서 관리하고 감독할 수 있는 경량 네이티브 데스크톱 워크벤치입니다.

무거운 통합 IDE, Electron/임베디드 웹뷰 런타임, 또는 클라우드 스케줄러를 지향하지 않습니다. 대신 `bash` 아래에서 `tmux`가 동작하듯 각 제공자의 공식 CLI 바이너리를 수정 없이 호스팅하면서 컨텍스트/승인/상태/검색을 통합 제어합니다.

![Lico Demo](doc/assets/lico-demo.gif)

## 핵심 특징

- **실행과 화면의 분리:** 백그라운드 세션 호스트(`lico host`)가 에이전트 프로세스, 출력 드레이닝, 영구 이벤트 로그를 창과 독립적으로 관리합니다. `lico gui` 창을 닫거나 숨겨도 실행 중인 작업은 중단되지 않습니다.
- **초경량 단일 Rust 바이너리:** 내장 웹뷰 없이 직접 그린 네이티브 클라이언트를 하나의 바이너리(`lico`)에 담았습니다.
  - 유휴 창 RSS: 약 `~26 MiB` (호스트 `~11 MiB`, 목표 `50 MiB` 미만)
  - 백그라운드 세션 10개 → 100개 확장 시 추가 메모리: `+1 MiB` 미만 (예산 `<= +10 MiB`)
  - 클린 클론 2회 기준 바이트 단위로 동일한 릴리스 바이너리 재현 가능
- **멀티 에이전트 협업 및 원격 제어:**
  - 로컬 디렉터리, Git worktree, SSH 원격 세션 통합 관리
  - Call Rooms, `@AgentName` 공유 컨텍스트 멘션, 크로스 프로바이더 세션 생성
  - 토큰 및 할당량(5시간 / 주간 7일) 실시간 추적, 승인 및 권한 모드 제어
  - GUI(`lico gui`), CLI(`lico`), 루프백 HTTP(`/v1`), 루프백 MCP 도구가 동일한 호스트 계약을 공유
- **결정은 대시보드 카드로:** 에이전트에게 사람의 선택이 필요하면 대화 속에 묻어 두지 않고 대시보드에 결정 카드를 올립니다. 카드에는 배경, 선택지마다의 장점과 단점, 에이전트의 추천이 있습니다. 하나를 고르면 그 답이 물어본 에이전트에게 메시지로 전달되고 일이 이어집니다.
- **로컬 모델, 이 컴퓨터와 SSH로 연결된 컴퓨터:** 이 컴퓨터나 SSH 설정에 있는 다른 컴퓨터에서 Ollama 또는 OpenAI 방식의 모델 서버를 찾아 줍니다. 하나를 고르면 대화가 열립니다. 다른 컴퓨터라면 Lico가 SSH 터널을 직접 만들고, 대화 기록은 그 컴퓨터에 남습니다. 키를 요구하는 다른 컴퓨터의 서버는 아직 지원하지 않습니다.
- **로컬 인덱스 기반 전체 대화 검색:** 툴바의 돋보기 아이콘 또는 `lico find WORDS` 명령으로 Claude, Codex, `agy`의 모든 대화(제목, 폴더, 발언)를 즉시 검색합니다. 백그라운드 최하 우선순위로 구축되는 로컬 FM-index를 사용하며(64 MiB 초과 기록은 32 MiB 조각으로 보관), 원격 머신은 `--ssh-host HOST` 옵션으로 SSH 연결 내부에서 검색합니다(호출 제한 8초).
- **공식 인증 및 엄격한 계정 격리:** 제공자의 공식 로그인 흐름만 사용하며 앱 소유 비밀 정보는 OS 키링에만 저장합니다(키링 사용 불가 시 평문 대체 없이 fail closed). 기본 계정을 바꿔도 실행 중인 작업 대상은 변경되지 않으며, 한도 초과/만료/로그인 오류 시 다른 계정이나 유료 과금 모드로 자동 전환하지 않습니다. 자체 에이전트 루프, API 클라이언트, 토큰 추출/재사용, 계정 풀링, 한도 우회 등은 범위에서 제외합니다.

## 지원 플랫폼

- **Linux:** 우선 지원
- **Windows:** 동일한 호스트/프로토콜 계약 위에서 후속 지원 예정

## 설치 및 실행

### 사전 요구사항

- 연동할 제공자 CLI(`claude`, `codex` 등)는 별도로 설치되어 있어야 합니다.
- 소스 빌드를 위해 Rust 툴체인(`cargo`)이 필요합니다.

### 배포판 내려받기

Linux x86_64용 실행 파일은 [Releases](https://github.com/abysslover/lico/releases)에서 받을 수 있습니다. Rust는 필요 없고, glibc 2.35 이상(예: Ubuntu 22.04 이상)이 필요합니다. 배포판은 소스보다 버전이 낮을 수 있습니다. 이 문서에 적힌 버전은 소스의 버전입니다.

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

### 소스 빌드 (클린 퍼블릭 클론 기준)

```sh
cargo build --release --locked -p lico    # target/release/lico
```

### 주요 명령어

- `lico` : 데스크톱 워크벤치 실행 (필요 시 `lico host` 자동 시작, 스크립트/에이전트 환경에서는 일반 명령 목록 출력)
- `lico gui` : 항상 워크벤치 GUI 실행
- `lico help` : 전체 명령어 목록 확인
- `lico status` / `lico capabilities` : CLI에서 로컬 호스트 상태 및 기능 확인
- `lico find WORDS` : 로컬 FM-index 기반 전체 대화 검색 (`--ssh-host HOST`로 원격 검색 가능)

### 재현 가능 빌드 검증

```sh
PYTHONPATH=src python3 -m lico_measure.suite acceptance
```

## 프로젝트 문서 맵

- 변경 이력: [CHANGELOG.md](CHANGELOG.md)
- 제품 사양서: [product_spec.md](doc/product/202610/20261023/00001_product_spec/product_spec.md)
- 로드맵: [roadmap.md](doc/product/202610/20261025/00001_roadmap/roadmap.md)
- 종단 간 가이드: [manual_end_to_end.md](doc/manual_end_to_end.md)
- 호스트 빌드 레퍼런스: [src/host/README.md](src/host/README.md)
- 현재 상태 및 승인 게이트: [PLAN.md](PLAN.md)
- 기여 가이드: [CONTRIBUTING.md](CONTRIBUTING.md)

## 후원 및 유지보수 지원 (Support Lico)

Lico는 Electron이나 웹뷰 없이 개인이 개발/유지보수하는 MIT 라이선스 오픈소스 프로젝트입니다.

여러 CLI 코딩 에이전트를 관리하는 데 Lico가 도움이 되셨다면 소소한 후원으로 개발을 응원해 주세요. 후원금은 지속적인 유지보수, 크로스 플랫폼 빌드, 그리고 멀티 에이전트 동작 검증을 위한 LLM API 비용에 사용됩니다.

- **GitHub Sponsors:** <https://github.com/sponsors/abysslover>

## 라이선스

[MIT License](LICENSE)

Lico는 독립적인 오픈소스 프로젝트입니다. 문서에 언급된 각 제공자 및 CLI 이름은 연동 대상을 식별하기 위한 것이며, 해당 기업의 공식 보증(endorsement)을 의미하지 않습니다.
