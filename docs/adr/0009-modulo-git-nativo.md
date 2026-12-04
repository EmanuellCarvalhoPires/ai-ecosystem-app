# ADR 0009 - Módulo Git nativo no app

Data: 02/12/2026. Substitui o ADR 0008 (Git Tools e Telegram fora do app) e encerra a decisão Q-10 (M14.1) para o Git. Origem: entrevista `grill-me` de 02/12/2026 sobre levar ao app as funções do plugin obsidian-git (vinzent03), AIE-95, AIE-154 e AIE-155.

## Contexto

O ADR 0008 deixou o Git no plugin AI Git Tools do Obsidian e o app só repassava as chamadas. Em 02/12/2026 o usuário declarou **todos os plugins do Obsidian descontinuados e fora de uso**: as 29 tools `git_*` ficaram sem quem as execute. Ao mesmo tempo, o usuário quer no app as funções do obsidian-git (painel de controle de versão, sync automático, histórico e diff, marcas e blame no editor, resolução de conflitos) e o AIE-95 pede versionamento automático de pastas com push para GitHub e Bitbucket.

## Decisão

1. **Motor nativo.** Um crate Rust novo (`git`) e um módulo `ModuloNativo` (`ai-git-tools`, mesmo id do plugin) chamam o programa `git` do PC. Nada de `libgit2` nem `gix`. Funciona com o Obsidian fechado. O app procura o `git.exe` nas pastas usuais do Git para Windows (não só no `PATH` da janela gráfica). Se não achar, baixa o MinGit portátil para `<pasta de dados>/git-mingit` (SHA-256 fixo, sem administrador). Sem o `git` e com o download falho, as telas e as tools dizem o que instalar.
2. **Todas as tools `git_*` no módulo.** As 29 tools do plugin (git local, GitHub, Bitbucket, histórico e eventos do projeto) passam a ser do módulo nativo, com os **mesmos ids e parâmetros**, acessíveis por `tools_run` (e `git_status`, `git_diff`, `git_log` continuam em `tools/list`). O código TypeScript do plugin em `obsidian-ai-git-tools` é só referência de contrato, lido sem alteração. Não há troca de rota nem modo sombra: o plugin não está em uso.
3. **Repositórios cadastrados.** O app mantém uma lista de repositórios (o cofre e quaisquer pastas ou clones), cada um com configuração própria: remoto, provedor, credencial, estratégia de pull, sync automático, filtros e modelo de mensagem.
4. **Sync automático com ativação explícita.** O commit-and-sync automático (por intervalo ou após parar de editar, mais pull ao abrir o app) vem **desligado**. Ligar o sync num repositório, depois de uma confirmação única que diz o que será enviado e para onde, vale como o pedido explícito exigido pelo princípio II; desligar revoga. A regra "sem commit e sem push sem pedido" continua valendo para os agentes de IA.
5. **Estratégia de pull por repositório.** `merge`, `rebase` ou `ff-only`, escolhida no cadastro antes de ativar o sync. Em conflito, o sync daquele repositório pausa, nunca resolve sozinho e marca os arquivos no painel. Em falha de rede ou credencial, mantém o commit local e tenta na rodada seguinte. Os avisos são só dentro do app (nenhum aviso pelo Telegram).
6. **Credenciais.** Cada repositório aponta para uma secret do Environment Keys. No `git`, o valor chega por um askpass interno e por variáveis de ambiente do processo filho, nunca na linha de comando, na URL, em log, em erro ou no Inspector. Nas APIs do GitHub e do Bitbucket, o placeholder é resolvido dentro do processo. Sem secret, vale o que o `git` do PC já tiver (Git Credential Manager, SSH).
7. **Sem política padrão.** As tools rodam direto, como no plugin desde a 0.3.0. O usuário cria regras `aprovar` ou `negar` se quiser.
8. **Interface completa na primeira entrega.** Painel de controle de versão com barra de status; sync automático; histórico e diff lado a lado com stage e reset de trechos; integração com o CodeMirror (marcas na margem, navegação entre trechos, blame com cores por idade, resolução de conflitos ours/theirs/ambos/base); gerenciamento (init, clone, remotos, branches, `.gitignore`, abrir no provedor, submódulos e apagar repositório com confirmação digitando o nome). Telas desenhadas no Pencil e aprovadas antes do código.
9. **Arquivos protegidos.** `segredos.enc`, `.env*`, chaves e o que `busca/credenciais.rs` e `index/protecao.rs` reconhecem como credencial nunca entram em stage automático, nem pelos botões, sem confirmação.

## Alternativas descartadas

- **Continuar no plugin** (ADR 0008): os plugins foram descontinuados, e a interface do editor precisa de resposta imediata.
- **Módulo opcional em repositório próprio** (plano M14.1): mais isolado, mas adia qualquer tela para depois de um SDK de módulos que ninguém usa ainda.
- **Só commit automático, push manual:** não atende o AIE-95.
- **Política `aprovar` padrão para push e merge:** recusada pelo usuário.
- **Telegram para avisos de sync:** a função do Telegram será descontinuada.

## Consequências

- As tools `git_*` ficam sem motor até o módulo nativo entregar a paridade; o fluxo de desenvolvimento com Jira fica parcial nesse intervalo.
- A Constituição ganha emendas: plugins do Obsidian descontinuados (princípio IV) e a ativação do sync como pedido explícito (princípio II).
- O ADR 0008 vira histórico. O Telegram AI Gateway não tem substituto decidido aqui.
- O app usa o `git` do sistema quando ele existe; senão baixa o MinGit para a pasta de dados (não vai no instalador NSIS).
