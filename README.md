<p align="center">
  <img src="https://cdn.simpleicons.org/rust/DEA584" width="52" alt="Rust" />
  <span style="font-size:34px; color:#888;">+</span>
  <img src="https://cdn.simpleicons.org/spring/6DB33F" width="52" alt="Spring" />
</p>

<h1 align="center">spring-init</h1>

<p align="center">
  <strong>Assistente interativo de terminal para criar projetos Spring Boot</strong><br />
  direto do <a href="https://start.spring.io">Spring Initializr</a>, sem sair do terminal.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.89%2B-DEA584?logo=rust&logoColor=white" alt="Rust 1.89+" />
  <img src="https://img.shields.io/badge/Spring%20Initializr-API-6DB33F?logo=spring&logoColor=white" alt="Spring Initializr" />
  <img src="https://img.shields.io/badge/TUI-ratatui-000000?logo=rust&logoColor=white" alt="ratatui" />
  <img src="https://img.shields.io/badge/build-cargo-555555" alt="Cargo" />
  <img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT" />
</p>

---

## A ideia

O `spring-init` **não gera código por conta própria**. Ele conversa com a API oficial do
[Spring Initializr](https://start.spring.io): busca os metadados disponíveis (versões do
Spring Boot, Java, build, dependências compatíveis), deixa você montar a configuração em
uma interface de terminal e envia a requisição para receber o ZIP oficial do projeto.

> Em outras palavras: **a interface é nossa, o template é o do Spring.**

| | |
|---|---|
| 🧭 **Guiado, não cego** | 5 etapas com revisão completa antes de baixar qualquer coisa |
| ⚡ **Assíncrono de verdade** | rede e extração rodam no Tokio; a UI continua responsiva |
| 🛡️ **Seguro por padrão** | nunca sobrescreve destino e valida o ZIP contra path traversal |
| 🧪 **Testável sem terminal** | estado puro + `wiremock`, sem internet nos testes |

---

## Como funciona

```text
   teclado ──► app (estado puro) ──► Command ──► executor (Tokio) ──► Initializr API
      ▲              │                                                     │
      │              │                                                     ▼
      └─── tui ◄─────┘ ◄────────────── AppEvent ◄─────── download / validação / ZIP
          (só desenha)
```

O estado não faz I/O de rede: ele apenas devolve um `Command`. O executor executa a
tarefa e devolve o resultado como `AppEvent`. É isso que permite testar o fluxo inteiro
sem terminal e sem internet (a única exceção é a checagem local de destino livre).

---

## Requisitos

- **Rust 1.89+** (edition 2024)
- **Internet** para consultar o Initializr e baixar o ZIP *(os testes não precisam)*
- **Toolchain de compilação da plataforma:**
  - **Windows:** Visual Studio Build Tools com *"Desenvolvimento para desktop com C++"*,
    ou toolchain GNU (`cargo +stable-x86_64-pc-windows-gnu build`) com MinGW-w64
  - **Linux:** `pkg-config` e headers do OpenSSL (`libssl-dev` / `openssl-devel`)
  - **macOS:** Xcode Command Line Tools

---

## Instalação

### Windows (forma rápida)

```bat
install.bat
```

O script compila em release (quando `link.exe` do MSVC está disponível), copia
`spring-init.exe` para `%USERPROFILE%\.cargo\bin` e garante que esse diretório está no
`PATH` do usuário. Depois, **abra um novo terminal** e rode `spring-init`.

Para desinstalar: apague `%USERPROFILE%\.cargo\bin\spring-init.exe`.

### Qualquer plataforma (Cargo)

```bash
cargo build --release        # binário em target/release/spring-init
cargo install --path .       # ou instala direto no PATH
```

Em máquinas com pouca memória livre: `cargo build -j 2`.

---

## Uso

```bash
spring-init                    # cria o projeto no diretório atual
spring-init --output ~/code    # cria dentro de ~/code
spring-init --help
spring-init --version
```

O projeto é criado em uma pasta com o nome do **Artifact ID**.

### Etapas

1. **Project** — nome, Group ID, Artifact ID, versão, descrição, pacote e diretório
2. **Options** — Spring Boot, Java, linguagem, build, empacotamento e formato de configuração
3. **Dependencies** — categorias da API, busca e seleção múltipla
4. **Review** — resumo completo antes de gerar
5. **Generate** — download, validação, extração e caminho final

### Teclado

| Tecla | Ação |
|---|---|
| `↑` `↓` | navegar |
| `Tab` / `Shift+Tab` | avançar / voltar entre campos |
| `Enter` | editar, abrir lista, confirmar |
| `←` `→` | trocar a opção sem abrir a lista |
| `Space` | marcar ou desmarcar dependência |
| `/` | buscar por nome, ID ou descrição |
| `Esc` | voltar, fechar ou cancelar a geração |
| `1` `2` `3` | na revisão, ir direto para uma etapa |
| `r` | atualizar os metadados |
| `q` | sair *(durante a digitação, use `Ctrl+C`)* |

Na lista de dependências, `[x]` indica selecionada e `[-]` incompatível com a versão do
Spring Boot escolhida.

---

## Garantias da geração

- Um destino já existente **nunca** é sobrescrito.
- A extração acontece em pasta temporária e só é renomeada no final — erro ou
  cancelamento não deixam projeto parcial.
- Entradas do ZIP com caminho absoluto, `..` escapando da raiz ou links simbólicos fazem
  a extração inteira ser recusada.
- Respostas HTTP e conteúdo extraído têm limite de tamanho.

---

## Arquitetura

| Módulo | Responsabilidade |
|---|---|
| `cli` | argumentos da linha de comando |
| `app` | estado do assistente, teclado e execução das tarefas assíncronas |
| `tui` | desenho das telas, sem alterar o estado |
| `initializr` | HTTP, metadados e parâmetros da geração |
| `project` | configuração, validação e extração segura |
| `error` | erros com mensagens voltadas ao usuário |

Stack: `ratatui` + `crossterm` (TUI), `tokio` (async), `reqwest` (HTTP), `serde`,
`clap`, `zip`, `tempfile`, `anyhow`/`thiserror`. Testes com `wiremock` e
`tests/fixtures/metadata.json`.

---

## Desenvolvimento

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Autoria e processo

Este projeto foi **idealizado, especificado, supervisionado e validado por Quitto**.
A arquitetura, as decisões de produto, o escopo, os critérios de segurança e a revisão
final são dele.

O [Claude Code](https://claude.com/claude-code) foi utilizado **como ferramenta de
escrita de código**, operando sob controle e direção do autor: ele implementou módulos
e testes conforme as decisões definidas, sem autonomia para definir arquitetura,
ampliar escopo ou aprovar o resultado.

| Responsabilidade | Quem |
|---|---|
| Visão, arquitetura, decisões e revisão | **Quitto** |
| Escrita de código e testes | Claude Code, sob supervisão |
| Validação final | **Quitto** |

---

## Fora do escopo

Não há backend, banco de dados, autenticação, Docker, execução do projeto gerado nem
gerenciamento de dependências após a geração.

---

## Licença

[MIT](LICENSE) © 2026 Gustavo Quitto
