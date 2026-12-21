# 0034 — Captura de página enxuta via WebView2 nativo e entrega por arquivo

Decidimos implementar a **Captura de página** (`web_screenshot`) como um **Módulo nativo** enxuto no Core exposto diretamente em `tools/list`, com o `crates/core` definindo uma porta/trait implementada em `src-tauri` via WebView2 já presente no Windows (usando CDP `Page.captureScreenshot` em sessão anônima limpa, sem cookies). A tool atende apenas `https://` público e `http://localhost`/`127.0.0.1` com bloqueio estrito de esquemas locais e IPs privados revalidado a cada redirect, grava o PNG em uma pasta temporária gerenciada pelo app com limpeza automática e devolve apenas o caminho do arquivo e metadados enxutos — focando em checagens visuais rápidas em 1 chamada para todos os agentes (Antigravity, Claude Code, Codex e Grok Build).

## Considered Options

- **Sessão autenticada com janela de login interativa, lista de domínios autorizados e ações `steps` (`click`/`hover`/`scroll`)**: descartado porque o custo de implementação e manutenção em Rust/COM + UI não se justifica frente ao subagente `browser` nativo do Antigravity e ao `chrome-devtools-mcp`, que já cobrem fluxos interativos e autenticados com mais maturidade.
- **Empacotar como Módulo opcional ou embutir Chromium/Playwright**: descartado porque o WebView2 já existe no Windows 10/11 e no `src-tauri`, evitando inflar o instalador.
- **Devolver a imagem em base64 inline no retorno MCP (`type: "image"`) ou aceitar `output_path` arbitrário**: descartado para preservar a economia de tokens (Princípio IX), manter compatibilidade com `tools_run` em lote e evitar escrita arbitrária fora do cofre (Princípio V).

## Consequences

- `crates/core` permanece livre de dependência do Tauri (Princípio VI), delegando a renderização WebView2 ao `src-tauri` por trait com fila serializada (1 captura por vez) e sem adicionar telas ou seções novas na UI do app.
- O contrato da `web_screenshot` fica mínimo (`url`, `full_page`, `viewport`), com timeout de 30s, teto de 10.000 px em `full_page`, limpeza automática da pasta `capturas/` (> 24h ou últimas 100) e retorno do PNG + `warning` também em HTTP 4xx/5xx.
