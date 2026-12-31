# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | **Español** | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex y agy en una pequeña ventana Pure Rust.** Ciérrala y siguen trabajando — en Linux y Windows 11.

![Lico](../assets/lico-demo.gif)

## Empezar

Descarga el binario de Linux en [Releases](https://github.com/abysslover/lico/releases) (o compila desde el código fuente en Linux y Windows 11 — ver [Acerca de Lico](../about.md#build)) y luego:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Pulsa **+**, elige un agente y escribe. ¿Falta el CLI de un proveedor? Lico lo instala bajo demanda en tu carpeta personal, y puedes alternar entre inglés y coreano en un clic.

## Deja que un agente pregunte a otro

Escribe `@` y su nombre. La pestaña dedicada **Relay** muestra lo que dijeron, y los controles aprobados **Broadcast** / **Fleet** permiten pausar, renovar o continuar varias sesiones juntas.

![Deja que un agente pregunte a otro](../assets/call.gif)

## Decide en el panel — o deja que el modo Automático siga

Un agente que necesita tu decisión coloca una tarjeta en **Dashboard** con pros, contras y recomendación. Activa **Automatic** cuando estés fuera: Lico elige la opción recomendada, muestra tendencias manual vs automático y te permite revisar o cambiar cualquier decisión después.

![Decide en el panel — o deja que el modo Automático siga](../assets/card.gif)

## Encuentra al instante cualquier conversación antigua

Abre la pestaña **Search** y escribe una palabra. Un índice local en vivo busca en chats principales, relevos entre agentes y subagentes — incluso cuando expiran los registros.

![Encuentra al instante cualquier conversación antigua](../assets/search.gif)

## Mira cuánto has usado

Consulta los tokens diarios, semanales y mensuales de Claude, Codex y agy en una sola pantalla local.

![Mira cuánto has usado](../assets/usage.png)

## Pensado para trabajos largos

- **Nuevos contextos sin cortes**: las conversaciones largas pasan a un contexto limpio sin compactar ni perder trabajo en segundo plano, enjambres o mensajes en cola.
- **Dictado por voz bajo demanda (Voice)**: activa el icono de teléfono para transmitir STT local al editor (clase `[voice]` + comandos manos libres `send`/`clear`/`undo`, cero RSS inactivo).
- **Catálogo local integrado**: busca proyectos registrados y carpetas raíz con `lico catalog list` / `find` sin configuración (o conecta `~/.config/lico/catalog.json`).
- **Imágenes originales**: pega o arrastra PNG, JPEG, WebP o GIF con tokens integrados y miniaturas al pasar el ratón.
- **Modelos locales**: detecta servidores compatibles con Ollama y OpenAI en este equipo o por SSH.
- **Solo llavero del sistema**: comparte entradas concretas (como `gh`, con renovación automática en el host) por cuenta sin tokens en texto plano.

## Úsalo desde un script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## Más

| Quiero | Leer |
|---|---|
| conocer cada pantalla | [Guía](../manual_end_to_end.md) |
| saber qué hace y qué nunca hace Lico con mis cuentas | [Acerca de Lico](../about.md) |
| compilarlo yo mismo (Linux / Windows 11) | [Acerca de Lico](../about.md#build) |
| ver qué ha cambiado | [Registro de cambios](../../CHANGELOG.md) |
| ayudar | [Contribuir](../../CONTRIBUTING.md) / [Patrocinar](https://github.com/sponsors/abysslover) |

Lico inicia el programa de cada proveedor sin modificarlo, igual que `tmux` inicia `bash`. Nunca elude un límite ni las condiciones de un proveedor.

[MIT](../../LICENSE). Proyecto independiente; los nombres de los proveedores no implican su respaldo.
