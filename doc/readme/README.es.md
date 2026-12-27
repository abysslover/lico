# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | **Español** | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex y agy en una sola ventana pequeña.** Ciérrala y siguen trabajando.

![Lico](../assets/lico-demo.gif)

## Empezar

Descarga el programa para Linux desde [Releases](https://github.com/abysslover/lico/releases) y luego:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Pulsa **+**, elige un agente y escribe.

## Deja que un agente pregunte a otro

Escribe `@` y su nombre. La pestaña **Call** muestra lo que se dijeron.

![Deja que un agente pregunte a otro](../assets/call.gif)

## Decide eligiendo una opción

Un agente que necesita tu decisión pone una tarjeta en el panel.

![Decide eligiendo una opción](../assets/card.png)

## Encuentra cualquier conversación antigua

Haz clic en la lupa y escribe una palabra.

![Encuentra cualquier conversación antigua](../assets/search.gif)

## Mira cuánto has usado

![Mira cuánto has usado](../assets/usage.png)

## Usa un modelo local

Lico encuentra servidores de tipo Ollama y OpenAI, en este equipo o por SSH. Elige uno y conversa.

## Úsalo desde un script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## Más

| Quiero | Leer |
|---|---|
| conocer cada pantalla | [Guía](../manual_end_to_end.md) |
| saber qué hace y qué nunca hace Lico con mis cuentas | [Acerca de Lico](../about.md) |
| compilarlo yo mismo | [Acerca de Lico](../about.md#build) |
| ver qué ha cambiado | [Registro de cambios](../../CHANGELOG.md) |
| ayudar | [Contribuir](../../CONTRIBUTING.md) / [Patrocinar](https://github.com/sponsors/abysslover) |

Lico inicia el programa de cada proveedor sin modificarlo, igual que `tmux` inicia `bash`. Nunca elude un límite ni las condiciones de un proveedor.

[MIT](../../LICENSE). Proyecto independiente; los nombres de los proveedores no implican su respaldo.
