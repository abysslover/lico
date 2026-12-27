# Lico (Lightweight Interface for CLI Orchestration)

[English](README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | **Português** | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

Uma bancada desktop nativa e ultraleve para orquestrar fluxos com agentes CLI (`v0.10.99`)

**Lico** é uma bancada desktop nativa e leve para supervisionar em uma única janela agentes de código CLI de longa duração (como Claude Code, Codex e `agy`) espalhados por várias pastas, contas e máquinas remotas.

Não pretende ser uma IDE pesada, um runtime com navegador embutido (Electron / WebView) nem um agendador em nuvem. De forma semelhante ao `tmux` sob o `bash`, ele hospeda os binários CLI oficiais de cada provedor sem modificações, unificando contexto, aprovações, status e busca.

![Lico Demo](doc/assets/lico-demo.gif)

## Principais recursos

- **Separação entre execução e interface:** O host de sessões em segundo plano (`lico host`) gerencia os processos dos agentes, a drenagem de saída e o log persistente de eventos independentemente da janela. Fechar ou ocultar o `lico gui` nunca interrompe tarefas em andamento.
- **Binário único em Rust ultraleve:** Cliente nativo desenhado diretamente sem WebView embutido, em um único binário (`lico`).
  - RSS da janela ociosa: `~26 MiB` (host `~11 MiB`, meta `< 50 MiB`)
  - Memória adicional ao escalar de 10 para 100 sessões em segundo plano: `< +1 MiB` (orçamento `<= +10 MiB`)
  - Builds reproduzíveis byte a byte verificados entre dois clones limpos
- **Colaboração multiagente e controle remoto:**
  - Gerenciamento de diretórios locais, Git worktrees e sessões remotas via SSH
  - Call Rooms, menções de contexto compartilhado `@AgentName` e criação de sessões entre provedores
  - Acompanhamento em tempo real de tokens e cotas (5 horas e semanal de 7 dias), aprovações e modos de permissão
  - GUI (`lico gui`), CLI (`lico`), HTTP em loopback (`/v1`) e ferramentas MCP em loopback compartilham o mesmo contrato de host
- **Decisões em cartões do painel:** Quando um agente precisa da sua escolha, ele não esconde a pergunta na conversa: coloca um cartão de decisão no painel (Dashboard) com o contexto, as vantagens e desvantagens de cada opção e a sua recomendação. A resposta chega como mensagem ao agente que perguntou, e o trabalho continua.
- **Modelos locais, neste computador ou por SSH:** O Lico procura servidores de modelos com interface Ollama ou OpenAI neste computador ou em outro da sua configuração SSH. Escolha um e a conversa começa. Se estiver em outro computador, o Lico cria o túnel SSH e o registro da conversa fica naquele computador. Servidores de outro computador que exigem uma chave ainda não são suportados.
- **Busca global local indexada:** Use a lupa da barra de ferramentas ou `lico find WORDS` para pesquisar em todas as conversas do Claude, Codex e `agy` (títulos, pastas e mensagens). Usa um FM-index local construído em baixa prioridade em segundo plano (blocos de 32 MiB acima de 64 MiB), com suporte a busca remota via `--ssh-host HOST` dentro da conexão SSH (limite de 8 s).
- **Autenticação oficial e isolamento estrito de contas:** Usa apenas os fluxos oficiais de login e armazena segredos do app exclusivamente no chaveiro do sistema operacional (fail closed sem fallback em texto plano). Alterar a conta padrão não muda tarefas em execução e nunca alterna automaticamente para outra conta ou modo pago em caso de limite ou erro.

## Plataformas suportadas

- **Linux:** Suporte prioritário
- **Windows:** Planejado em seguida sobre o mesmo contrato de host e protocolo

## Instalação e uso

### Pré-requisitos

- Instale separadamente os CLIs oficiais dos provedores (`claude`, `codex`, etc.).
- Requer a toolchain Rust (`cargo`) para compilar a partir do código-fonte.

### Baixar uma versão publicada

Os binários para Linux x86_64 estão em [Releases](https://github.com/abysslover/lico/releases). Rust não é necessário; é preciso glibc 2.35 ou mais recente (por exemplo, Ubuntu 22.04 ou mais recente). A versão publicada pode ser mais antiga que o código-fonte: o número nesta página é o do código-fonte.

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

### Compilar a partir do código-fonte

```sh
cargo build --release --locked -p lico    # target/release/lico
```

### Comandos principais

- `lico` : Inicia a bancada desktop (inicia `lico host` automaticamente se necessário)
- `lico gui` : Inicia sempre a interface gráfica
- `lico help` : Lista todos os comandos
- `lico status` / `lico capabilities` : Verifica o status e as capacidades do host local
- `lico find WORDS` : Pesquisa em todas as conversas locais (`--ssh-host HOST` para busca remota)

### Verificação de build reproduzível

```sh
PYTHONPATH=src python3 -m lico_measure.suite acceptance
```

## Mapa de documentação

- Registro de alterações: [CHANGELOG.md](CHANGELOG.md)
- Especificação do produto: [product_spec.md](doc/product/202610/20261023/00001_product_spec/product_spec.md)
- Roadmap: [roadmap.md](doc/product/202610/20261025/00001_roadmap/roadmap.md)
- Guia ponta a ponta: [manual_end_to_end.md](doc/manual_end_to_end.md)
- Referência de build do host: [src/host/README.md](src/host/README.md)
- Status atual e critérios de aceitação: [PLAN.md](PLAN.md)
- Guia de contribuição: [CONTRIBUTING.md](CONTRIBUTING.md)

## Apoie o Lico

Lico é um projeto open-source independente sob licença MIT, feito sem Electron ou WebViews.

Se o Lico economiza seu tempo gerenciando fluxos com Claude Code, Codex ou múltiplos agentes CLI, considere patrocinar o desenvolvimento. As contribuições financiam diretamente a manutenção contínua, builds multiplataforma e custos de API de LLM para testes multiagente.

- **GitHub Sponsors:** <https://github.com/sponsors/abysslover>

## Licença

[MIT License](LICENSE)

Lico é um projeto open-source independente. Os nomes de provedores mencionados servem apenas para identificar integrações compatíveis e não implicam endosso oficial.
