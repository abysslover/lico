# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | **한국어**

**Claude Code, Codex, agy를 작은 창 하나에서.** 창을 닫아도 일은 계속됩니다.

![Lico](../assets/lico-demo.gif)

## 시작하기

[Releases](https://github.com/abysslover/lico/releases)에서 Linux용 프로그램을 받은 뒤:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

**+** 를 누르고, 에이전트를 고르고, 글을 쓰면 됩니다.

## 에이전트끼리 묻게 하기

`@` 뒤에 이름을 쓰세요. 주고받은 말은 **Call** 탭에서 볼 수 있습니다.

![에이전트끼리 묻게 하기](../assets/call.gif)

## 선택지를 골라 결정하기

결정이 필요한 에이전트는 대시보드에 카드를 올립니다.

![선택지를 골라 결정하기](../assets/card.png)

## 예전 대화 찾기

돋보기를 누르고 단어를 쓰세요.

![예전 대화 찾기](../assets/search.gif)

## 사용량 보기

![사용량 보기](../assets/usage.png)

## 로컬 모델 쓰기

이 컴퓨터나 SSH로 연결된 컴퓨터에서 Ollama, OpenAI 방식 서버를 찾아 줍니다. 하나를 골라 대화하세요.

## 스크립트에서 쓰기

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## 더 보기

| 하고 싶은 일 | 읽을 문서 |
|---|---|
| 모든 화면 익히기 | [사용 안내](../manual_end_to_end.md) |
| Lico가 내 계정으로 하는 일과 하지 않는 일 | [Lico 소개](../about.md) |
| 직접 빌드하기 | [Lico 소개](../about.md#build) |
| 바뀐 점 보기 | [변경 이력](../../CHANGELOG.md) |
| 돕기 | [기여 안내](../../CONTRIBUTING.md) / [후원](https://github.com/sponsors/abysslover) |

Lico는 `tmux`가 `bash`를 띄우듯 각 회사의 프로그램을 고치지 않고 그대로 실행합니다. 사용 한도나 약관을 우회하지 않습니다.

[MIT](../../LICENSE). 독립 프로젝트입니다. 회사 이름은 연동 대상을 가리킬 뿐, 보증을 뜻하지 않습니다.
