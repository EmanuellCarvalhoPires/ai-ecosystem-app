# ADR 0015 - Forge Preview

Data: 25/11/2026.

Status: removido em 01/12/2026. O módulo foi retirado do app por decisão do usuário: crate, comandos, tela, estilos e dependência foram apagados. O texto abaixo fica como histórico.

## Contexto

Ver a interface (Custom UI) de um app Atlassian Forge hoje exige `forge deploy` e um site Jira, ou uma página HTML paralela com um mock do `@forge/bridge` mantido à mão em cada repositório. O módulo Forge Preview mostra essa interface dentro do app, a partir só da pasta raiz do repositório, sem alterar nenhum arquivo dele.

## Decisão

1. Crate novo `ai-ecosystem-forge-preview` (`crates/forge-preview`), testável com `cargo test` e sem depender do Tauri. `src-tauri/src/forge_preview.rs` só traz os comandos (`forge_preview_*`) e o estado (`EstadoForgePreview`: uma prévia e um build por vez).
2. O módulo da casca é `forgepreview` (tela em `ui/src/telas/forge-preview`). A lista de repositórios recentes fica em `forge-preview.json` na pasta de dados, gravada por `pastas::gravar_atomico` (até 20, o mais antigo sai). A pasta do repositório nunca é gravada.
3. O manifesto é lido com `serde_yaml`: cada entrada de `modules` que tem `resource` (ou `view.resource`, ou `edit.resource`, que vira uma tela de edição à parte) vira um módulo de interface, com `moduleKey`, tipo, título, recurso, pasta estática, existência de build e de `index.html`. Entradas com `render: native` (UI Kit) aparecem com aviso, sem prévia. Dois módulos com o mesmo bundle (Clonador de Projetos) são dois itens que só mudam o `moduleKey`.
4. O servidor é axum em `127.0.0.1`, porta efêmera do sistema. Só GET e HEAD; recusa `Host` que não seja `127.0.0.1:<porta>` ou `localhost:<porta>`; resolve o caminho decodificado e recusa `..`, barra invertida, `:` (unidade e fluxo NTFS), NUL e qualquer coisa que escape da pasta do recurso depois do `canonicalize` (inclui links simbólicos). Respostas com `Cache-Control: no-store` e `nosniff`. A pasta servida sai do manifesto lido de novo em cada ativação, nunca de um caminho enviado pela interface.
5. O `index.html` recebe o shim logo depois de `<head>`, antes de qualquer script do app. O shim define `globalThis.__bridge.callBridge`, que é o que o `@forge/bridge` (v7) usa. Responde `getContext` (moduleKey, tipo, tema, `localId`, `cloudId`, conta, projeto e issue de exemplo; gadget traz `entryPoint`), `enableTheming` (atributos `data-color-mode` e `data-theme`), `invoke` e `fetchProduct` com vazio (`{}`), `router` sem quebrar, eventos locais e o restante com valores neutros. Cada chamada vai para `console.debug` e para o pai (contador "chamadas interceptadas"). O tema muda sem recarregar, por `postMessage` do pai.
6. O observador (`notify`, com espera de 500 ms sem eventos) emite `forge-preview://recarregar` quando um build grava na pasta do recurso ativo. O botão Buildar roda `npm run <script>` na raiz (preferência: `build:frontend`, `build:ui`, `build:custom-ui`, `build:static`, `build`), só se o script existir no `package.json`, um por vez, e emite a saída em `forge-preview://build`. Ao fim, a tela lê o manifesto de novo (a pasta de build pode ter acabado de nascer).
7. Molduras por tipo de módulo: página cheia (`globalPage`, `adminPage`, `projectPage`, `projectSettingsPage` e os outros), gadget (`dashboardGadget`; cartão que a pessoa redimensiona) e painel da issue (`issueContext`, `issuePanel`, `issueGlance`, `issueActivity`, `issueAction`; coluna estreita). O iframe usa `sandbox` sem `allow-top-navigation`.

Fora do escopo (v1): painel de mocks por resolver, proxy real para o Jira, execução dos resolvers, UI Kit (`@forge/react`) e dev server do repositório. O shim não emula o canal `post-robot` de versões antigas do `@forge/bridge`; só `globalThis.__bridge`, que as versões atuais usam.
