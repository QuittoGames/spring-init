# spring-init

Assistente de terminal (TUI) para criar projetos Spring Boot usando o
[Spring Initializr](https://start.spring.io). A ferramenta não gera código por
conta própria: ela lê as opções da API, envia a sua configuração e extrai o ZIP.

## Requisitos

- Rust 1.89 ou mais novo.
- Acesso à internet para usar a ferramenta (os testes não precisam).
- Compilador e linker da plataforma:
  - **Windows:** Visual Studio Build Tools com "Desenvolvimento para desktop com C++",
    ou o toolchain GNU (`cargo +stable-x86_64-pc-windows-gnu build`) com MinGW-w64.
  - **Linux:** `pkg-config` e os headers do OpenSSL (`libssl-dev` ou `openssl-devel`).
  - **macOS:** Xcode Command Line Tools.

## Instalação

```bash
# compilar (binário em target/release/spring-init)
cargo build --release

# ou instalar no PATH
cargo install --path .
```

Em máquinas com pouca memória livre, limite o paralelismo: `cargo build -j 2`.

## Uso

```bash
spring-init                    # cria o projeto no diretório atual
spring-init --output ~/code    # cria dentro de ~/code
spring-init --help
spring-init --version
```

O projeto é criado em uma pasta com o nome do **Artifact ID**.

### Etapas

1. **Project:** nome, Group ID, Artifact ID, versão, descrição, pacote e diretório.
2. **Options:** Spring Boot, Java, linguagem, build, empacotamento e formato de configuração.
3. **Dependencies:** categorias da API, busca e seleção múltipla.
4. **Review:** resumo completo antes de gerar.
5. **Generate:** download, validação, extração e caminho final.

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
| `q` | sair (durante a digitação, use `Ctrl+C`) |

Na lista de dependências, `[x]` é selecionada e `[-]` é incompatível com a versão
do Spring Boot escolhida.

## Garantias da geração

- Um destino já existente nunca é sobrescrito.
- A extração acontece em uma pasta temporária, renomeada só no final. Se houver
  erro ou cancelamento, não sobra projeto parcial.
- Entradas do ZIP com caminho absoluto, `..` para fora da raiz ou links
  simbólicos fazem a extração inteira ser recusada.
- Respostas e conteúdo extraído têm limite de tamanho.

## Arquitetura

```text
teclado ──► app (estado) ──► Command ──► executor ──► initializr / project
   ▲              │                                          │
   └── tui ◄──────┘             AppEvent ◄───────────────────┘
          (só desenha)
```

| Módulo | Responsabilidade |
|---|---|
| `cli` | argumentos da linha de comando |
| `app` | estado do assistente, teclado e execução das tarefas assíncronas |
| `tui` | desenho das telas, sem alterar o estado |
| `initializr` | HTTP, metadados e parâmetros da geração |
| `project` | configuração, validação e extração segura |
| `error` | erros com mensagens para o usuário |

O estado nunca faz I/O de rede: ele devolve um `Command`, o executor roda a tarefa
no Tokio e o resultado volta como `AppEvent`. Por isso o fluxo é testável sem
terminal e sem internet. A exceção é a checagem local de que o destino está livre.

## Desenvolvimento

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Os testes usam um servidor HTTP simulado (`wiremock`) e o exemplo de metadados em
`tests/fixtures/metadata.json`.

## Fora do escopo

Não há backend, banco de dados, autenticação, Docker, execução do projeto gerado
nem gerenciamento de dependências depois da geração.
