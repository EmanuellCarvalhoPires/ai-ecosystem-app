# AI Ecosystem

App desktop para Windows em que a IA trabalha junto com você nas suas notas, sem ver os seus dados sensíveis. Feito com Tauri 2 (núcleo em Rust) e interface em React + TypeScript.

O AI Ecosystem guarda notas em Markdown, expõe um servidor MCP local (somente em `127.0.0.1`) para agentes como Claude Code e Antigravity, mantém os segredos em um cofre cifrado que a IA nunca lê e traz módulos como Kanban, busca, Git nativo, sessões de IA e documentos.

## Download

Baixe o instalador (`AI Ecosystem_<versão>_x64-setup.exe`) na aba **Releases** do repositório. O app se atualiza sozinho a partir das próximas versões.

> Os instaladores da Onda beta ainda não têm assinatura de código (Authenticode): o Windows SmartScreen pode mostrar um aviso na primeira execução. Clique em **Mais informações → Executar assim mesmo**.

## Pré-requisitos para compilar

- Node 24 e npm
- Rust estável com o alvo MSVC (`rustup default stable-msvc`)
- Visual Studio Build Tools com o workload de C++
- WebView2 (já vem no Windows 11)

## Comandos

```
npm install
npm run tauri dev
```

Gerar o instalador NSIS:

```
npm run tauri build
```

Testes e verificações:

```
npm run lint
npm test
npm run build
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Onde o app guarda os dados

Em `%APPDATA%\AI Ecosystem` (ou na pasta da variável `AI_ECOSYSTEM_DADOS`): `config.json`, `servico.json` (arquivo de descoberta, só enquanto destravado) e `uso.sqlite`. Quem usou a versão provisória (`AI Ecosystem 2.0`) tem a pasta migrada automaticamente na primeira abertura.

## Módulos opcionais

Os módulos opcionais (Moldes, Sticky Notes e Foco, Grafo de Código e Busca com IA local) ficam no repositório `ai-ecosystem-modulos` e são instalados pelo app, em Configurações → Catálogo de módulos.

## Licença

[MIT](LICENSE)
