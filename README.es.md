# Lico (Lightweight Interface for CLI Orchestration)

[English](README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | **Español** | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

Un banco de trabajo de escritorio nativo y ultraligero para flujos de trabajo con agentes (`v0.10.99`)

**Lico** es un banco de trabajo de escritorio nativo y ligero para supervisar en una sola ventana agentes de programación CLI de larga duración (como Claude Code, Codex y `agy`) repartidos entre múltiples carpetas, cuentas y máquinas remotas.

No busca ser un IDE completo, un entorno con navegador embebido (Electron/WebView) ni un planificador en la nube. Al igual que `tmux` bajo `bash`, aloja sin modificaciones los ejecutables CLI oficiales de cada proveedor mientras unifica contexto, aprobaciones, estado y búsqueda.

![Lico Demo](doc/assets/lico-demo.gif)

## Características principales

- **Separación entre ejecución e interfaz:** El host de sesiones en segundo plano (`lico host`) gestiona los procesos, el drenaje de salida y el registro persistente de eventos de forma independiente a la ventana. Cerrar u ocultar `lico gui` nunca interrumpe las tareas en curso.
- **Binario único de Rust ultraligero:** Cliente nativo dibujado directamente sin WebView embebido, distribuido como un solo binario (`lico`).
  - RSS de ventana en reposo: `~26 MiB` (host `~11 MiB`, objetivo `< 50 MiB`)
  - Memoria adicional al escalar de 10 a 100 sesiones en segundo plano: `< +1 MiB` (presupuesto `<= +10 MiB`)
  - Compilaciones reproducibles byte a byte verificadas entre dos clones limpios
- **Colaboración multiagente y control remoto:**
  - Gestión de directorios locales, Git worktrees y sesiones remotas por SSH
  - Call Rooms, menciones de contexto compartido `@AgentName` y creación de sesiones entre proveedores
  - Seguimiento en tiempo real de tokens y cuotas (5 horas y semanal de 7 días), control de aprobaciones y modos de permisos
  - GUI (`lico gui`), CLI (`lico`), HTTP en loopback (`/v1`) y herramientas MCP en loopback comparten el mismo contrato de host
- **Las decisiones, en tarjetas del panel:** Cuando un agente necesita que elijas, no esconde la pregunta en la conversación: pone una tarjeta de decisión en el panel (Dashboard) con el contexto, las ventajas y desventajas de cada opción y su recomendación. Tu respuesta llega como mensaje al agente que preguntó y el trabajo continúa.
- **Modelos locales, en este equipo o por SSH:** Lico busca servidores de modelos con interfaz de Ollama u OpenAI en este equipo o en otro de tu configuración SSH. Eliges uno y se abre la conversación. Si está en otro equipo, Lico crea el túnel SSH y el registro de la conversación se guarda allí. Los servidores de otro equipo que piden una clave todavía no son compatibles.
- **Búsqueda global local indexada:** Usa la lupa de la barra de herramientas o `lico find WORDS` para buscar en todas las conversaciones de Claude, Codex y `agy` (títulos, carpetas y mensajes). Emplea un FM-index local construido en segundo plano con prioridad mínima (fragmentos de 32 MiB al superar 64 MiB) y permite buscar en equipos remotos con `--ssh-host HOST` dentro de la conexión SSH (límite de 8 s).
- **Autenticación oficial y aislamiento estricto de cuentas:** Solo utiliza los flujos oficiales de inicio de sesión y guarda los secretos propios únicamente en el llavero del sistema operativo (fail closed sin respaldo en texto plano). Cambiar la cuenta predeterminada no altera tareas activas y nunca cambia automáticamente a otra cuenta o modo de pago al agotarse una cuota o producirse un error.

## Plataformas compatibles

- **Linux:** Soporte prioritario
- **Windows:** Planificado posteriormente sobre el mismo contrato de host y protocolo

## Instalación y uso

### Requisitos previos

- Instala por separado los CLI oficiales de los proveedores (`claude`, `codex`, etc.).
- Se requiere la cadena de herramientas de Rust (`cargo`) para compilar desde el código fuente.

### Descargar una versión publicada

Los binarios para Linux x86_64 están en [Releases](https://github.com/abysslover/lico/releases). No hace falta Rust; se necesita glibc 2.35 o posterior (por ejemplo, Ubuntu 22.04 o posterior). La versión publicada puede ser anterior a la del código fuente: el número que aparece en esta página es el del código fuente.

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

### Compilar desde el código fuente

```sh
cargo build --release --locked -p lico    # target/release/lico
```

### Comandos principales

- `lico` : Abre el banco de trabajo de escritorio (inicia `lico host` automáticamente si hace falta)
- `lico gui` : Inicia siempre la interfaz gráfica
- `lico help` : Muestra todos los comandos disponibles
- `lico status` / `lico capabilities` : Consulta el estado y las capacidades del host local
- `lico find WORDS` : Busca en todo el historial local (`--ssh-host HOST` para equipos remotos)

### Verificación de compilación reproducible

```sh
PYTHONPATH=src python3 -m lico_measure.suite acceptance
```

## Mapa de documentación

- Historial de cambios: [CHANGELOG.md](CHANGELOG.md)
- Especificación del producto: [product_spec.md](doc/product/202610/20261023/00001_product_spec/product_spec.md)
- Hoja de ruta: [roadmap.md](doc/product/202610/20261025/00001_roadmap/roadmap.md)
- Guía de extremo a extremo: [manual_end_to_end.md](doc/manual_end_to_end.md)
- Referencia de compilación del host: [src/host/README.md](src/host/README.md)
- Estado actual y criterios de aceptación: [PLAN.md](PLAN.md)
- Guía de contribución: [CONTRIBUTING.md](CONTRIBUTING.md)

## Apoya a Lico

Lico es un proyecto independiente de código abierto bajo licencia MIT, construido sin Electron ni WebViews.

Si Lico te ahorra tiempo gestionando tus flujos con Claude Code, Codex u otros agentes CLI, considera patrocinar su desarrollo. Las contribuciones se destinan directamente al mantenimiento continuo, compilaciones multiplataforma y costos de API de LLM para pruebas multiagente.

- **GitHub Sponsors:** <https://github.com/sponsors/abysslover>

## Licencia

[MIT License](LICENSE)

Lico es un proyecto independiente de código abierto. Los nombres de proveedores mencionados se utilizan únicamente para identificar las integraciones compatibles y no implican respaldo oficial.
