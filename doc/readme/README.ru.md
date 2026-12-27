# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | **Русский** | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex и agy в одном маленьком окне.** Закройте его, и они продолжат работать.

![Lico](../assets/lico-demo.gif)

## Начало

Скачайте программу для Linux на странице [Releases](https://github.com/abysslover/lico/releases), затем:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Нажмите **+**, выберите агента и пишите.

## Пусть один агент спросит другого

Введите `@` и его имя. Вкладка **Call** показывает, что они сказали.

![Пусть один агент спросит другого](../assets/call.gif)

## Решайте, выбирая вариант

Агент, которому нужно ваше решение, кладёт карточку на панель.

![Решайте, выбирая вариант](../assets/card.png)

## Найдите любой старый разговор

Нажмите на лупу и введите слово.

![Найдите любой старый разговор](../assets/search.gif)

## Смотрите, сколько израсходовано

![Смотрите, сколько израсходовано](../assets/usage.png)

## Используйте локальную модель

Lico находит серверы типа Ollama и OpenAI на этом компьютере или по SSH. Выберите один и начинайте разговор.

## Используйте из скрипта

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## Ещё

| Я хочу | Читать |
|---|---|
| изучить все экраны | [Руководство](../manual_end_to_end.md) |
| узнать, что Lico делает и чего никогда не делает с моими аккаунтами | [О Lico](../about.md) |
| собрать самостоятельно | [О Lico](../about.md#build) |
| посмотреть, что изменилось | [История изменений](../../CHANGELOG.md) |
| помочь | [Как участвовать](../../CONTRIBUTING.md) / [Поддержать](https://github.com/sponsors/abysslover) |

Lico запускает собственную программу каждого поставщика без изменений, как `tmux` запускает `bash`. Он никогда не обходит лимиты и условия поставщиков.

[MIT](../../LICENSE). Независимый проект; названия поставщиков не означают их одобрения.
