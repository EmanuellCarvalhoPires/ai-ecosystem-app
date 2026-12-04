# ADR 0008 - Git Tools e Telegram fora do app

> **Superado pelo ADR 0009 em 02/12/2026** (módulo Git nativo; plugins do Obsidian descontinuados). Mantido como histórico.

Data: 16/11/2026. Substitui o ADR 0004 (plugins filhos, M4).

## Contexto

O marco M4 hospedava os plugins AI Git Tools e Telegram AI Gateway como processos filhos em Node, dentro do app. Isso exigia configurar à mão o caminho do Node e o do script `.cjs` de cada plugin, mantinha um protocolo próprio (JSON-RPC por stdio, canal e supervisor com reinício) e um anfitrião de segredos só para esses processos.

## Decisão

Remover do app tudo o que hospedava os dois plugins: o crate `ai-ecosystem-plugins`, a configuração `plugins_filhos`, os comandos e a seção "Plugins do app" da interface, e o barramento de aviso do Telegram. `ai-git-tools` e `telegram-ai-gateway` saem de `MODULOS_PORTADOS` e passam a ser só plugins do Obsidian, roteados para o plugin como qualquer módulo não portado (um `servico` ou `sombra` antigo em `modulos.json` vale como `plugin`). O `config.json` de quem usou o M4 ainda tem a chave `plugins_filhos`: ela é ignorada ao carregar e some no próximo salvamento.

Os dois módulos voltarão como módulos Rust novos e opcionais, em repositórios próprios, instaláveis no cofre depois da Fase 2, sem alterar os plugins do Obsidian.

## Consequências

- Git Tools e Telegram voltam a depender do plugin do Obsidian aberto.
- O app fica menor e sem processo filho, sem Node e sem script a configurar.
- A pasta `plugins\<modulo>\` da pasta de dados deixa de ser usada; os arquivos antigos ficam no disco e podem ser apagados à mão.
- Os contratos compartilhados com os módulos que ficam (cofre de segredos, executor de tools, Inspector, `ModuloNativo` e `FabricaModulo`) continuam como estavam.
