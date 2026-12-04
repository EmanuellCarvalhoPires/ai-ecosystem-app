//! Catálogo das 29 tools do módulo `ai-git-tools` (mesmos ids, parâmetros, categorias e efeitos
//! do plugin `obsidian-ai-git-tools`).

use ai_ecosystem_core::catalogo::ToolCatalogo;
use serde_json::{json, Value};

use crate::MODULO;

fn repo_prop() -> Value {
    json!({
        "type": "string",
        "description": "Nome do projeto (nota com a tag dev/projeto e clone local) ou caminho absoluto de um repositório git."
    })
}

fn projeto_prop() -> Value {
    json!({
        "type": "string",
        "description": "Nome do projeto (nota com a tag dev/projeto e clone local). Não aceita caminho."
    })
}

fn obj(properties: Value, required: &[&str]) -> Value {
    if required.is_empty() {
        json!({
            "type": "object",
            "properties": properties,
            "additionalProperties": false
        })
    } else {
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn tool(
    id: &str,
    titulo: &str,
    resumo: &str,
    descricao: &str,
    categoria: &str,
    efeito: &str,
    schema: Value,
) -> ToolCatalogo {
    ToolCatalogo {
        id: id.to_string(),
        modulo: MODULO.to_string(),
        titulo: Some(titulo.to_string()),
        resumo: resumo.to_string(),
        descricao: descricao.to_string(),
        categoria: categoria.to_string(),
        efeito: efeito.to_string(),
        exposicao: "indice".to_string(),
        kind: "tool".to_string(),
        schema: Some(schema),
        substituta: None,
    }
}

/// Devolve as 29 definições de tools do módulo `ai-git-tools`.
pub fn catalogo() -> Vec<ToolCatalogo> {
    vec![
        // -------------------------------------------------------------------
        // 16 tools locais (AIE-227)
        // -------------------------------------------------------------------
        tool(
            "git_status",
            "Estado do repositório",
            "Estado da árvore de trabalho e do stage do repositório",
            "Mostra a branch atual, o upstream, quantos commits o local está à frente e atrás, e os arquivos no stage, fora do stage, não rastreados e em conflito. Com remoto=true inclui os remotos sem credenciais, o provedor, o dono, o slug, a branch padrão e se há secret configurada. Só lê.",
            "git/leitura",
            "leitura",
            obj(
                json!({
                    "repo": repo_prop(),
                    "remoto": { "type": "boolean", "description": "Inclui remotos (sem credenciais), provedor, dono, slug, branch padrão e se há secret." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_diff",
            "Diferenças",
            "Diferenças da worktree, do stage ou entre referências",
            "Mostra as diferenças da árvore de trabalho (worktree), do stage (staged) ou entre duas referências (refs). Aceita sinônimos: unstaged/working = worktree; stage/cached/index = staged.",
            "git/leitura",
            "leitura",
            obj(
                json!({
                    "repo": repo_prop(),
                    "alvo": { "type": "string", "description": "worktree, staged ou refs (sinônimos aceitos)." },
                    "base": { "type": "string", "description": "Referência de partida (obrigatória com alvo=refs)." },
                    "head": { "type": "string", "description": "Referência de chegada (padrão HEAD)." },
                    "caminhos": { "type": "array", "items": { "type": "string" }, "description": "Limita o diff a estes caminhos relativos." },
                    "stat": { "type": "boolean", "description": "Mostra só o resumo por arquivo (--stat)." },
                    "contexto": { "type": "integer", "minimum": 0, "maximum": 1000, "description": "Linhas de contexto (-U)." },
                    "max_bytes": { "type": "integer", "minimum": 0, "maximum": 5000000, "description": "Limite em bytes (padrão 40000)." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_log",
            "Histórico de commits",
            "Histórico de commits com filtros por autor, data e caminho",
            "Lista commits (hash curto, data, autor, assunto; padrão 10) com filtros por referência, intervalo, datas, autor e caminho. Com hash devolve o commit completo e estatísticas.",
            "git/leitura",
            "leitura",
            obj(
                json!({
                    "repo": repo_prop(),
                    "ref": { "type": "string", "description": "Branch, tag ou hash (padrão HEAD)." },
                    "limite": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Máximo de commits (padrão 10)." },
                    "desde": { "type": "string", "description": "Só commits depois desta data." },
                    "ate": { "type": "string", "description": "Só commits até esta data." },
                    "autor": { "type": "string", "description": "Filtra pelo autor." },
                    "caminho": { "type": "string", "description": "Filtra por caminho relativo." },
                    "intervalo": { "type": "string", "description": "Intervalo a..b ou a...b." },
                    "hash": { "type": "string", "description": "Hash de um commit específico." },
                    "completo": { "type": "boolean", "description": "Inclui hash inteiro, e-mail, pais e data ISO." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_blame",
            "Autoria das linhas",
            "Autoria e data da última alteração de cada linha",
            "Mostra, para cada linha de um arquivo (ou intervalo de linhas), o commit da última alteração. Limitado a 2000 linhas. Só lê.",
            "git/leitura",
            "leitura",
            obj(
                json!({
                    "repo": repo_prop(),
                    "caminho": { "type": "string", "description": "Arquivo relativo ao repositório." },
                    "linha_inicio": { "type": "integer", "minimum": 1, "description": "Primeira linha." },
                    "linha_fim": { "type": "integer", "minimum": 1, "description": "Última linha." },
                    "ref": { "type": "string", "description": "Referência (padrão HEAD)." }
                }),
                &["repo", "caminho"],
            ),
        ),
        tool(
            "git_branches",
            "Branches",
            "Lista branches locais e remotas com status de upstream",
            "Lista branches locais com upstream, commits à frente e atrás e último commit. Com remotas=true inclui remotas e consulta ls-remote.",
            "git/leitura",
            "leitura",
            obj(
                json!({
                    "repo": repo_prop(),
                    "remotas": { "type": "boolean", "description": "Inclui branches remotas e consulta ls-remote." },
                    "mescladas_em": { "type": "string", "description": "Filtra branches já mescladas nesta referência." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_add",
            "Colocar no stage",
            "Adiciona arquivos alterados ao stage para commit",
            "Coloca arquivos no stage (caminhos OU todos=true). Recusa arquivos sensíveis (.env, segredos.enc, chaves, .deploy-target, data.json) sem confirmar_sensivel=true.",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "caminhos": { "type": "array", "items": { "type": "string" }, "description": "Caminhos relativos a colocar no stage." },
                    "todos": { "type": "boolean", "description": "Coloca tudo no stage (git add -A)." },
                    "confirmar_sensivel": { "type": "boolean", "description": "Permite adicionar arquivos sensíveis." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_commit",
            "Criar commit",
            "Cria um commit com as alterações que estão no stage",
            "Cria um commit com o que está no stage. Nunca usa --amend nem --no-verify. Recusa com nada_a_commitar quando o stage está vazio (salvo permitir_vazio=true).",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "mensagem": { "type": "string", "description": "Título do commit." },
                    "descricao": { "type": "string", "description": "Descrição longa do commit." },
                    "permitir_vazio": { "type": "boolean", "default": false, "description": "Permite commit vazio (--allow-empty)." }
                }),
                &["repo", "mensagem"],
            ),
        ),
        tool(
            "git_checkout",
            "Trocar ou criar branch",
            "Troca de branch ou cria nova branch de trabalho",
            "Troca de branch (git switch) ou cria uma nova com criar=true (git switch -c), a partir de base ou do HEAD atual.",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "branch": { "type": "string", "description": "Branch de destino ou nome da nova branch." },
                    "criar": { "type": "boolean", "default": false, "description": "Cria a branch." },
                    "base": { "type": "string", "description": "Base da nova branch (só com criar=true)." }
                }),
                &["repo", "branch"],
            ),
        ),
        tool(
            "git_fetch",
            "Buscar do remoto",
            "Busca branches e tags novas do remoto sem alterar o código",
            "Traz do remoto (padrão origin) as branches e tags novas (git fetch --tags, sem --prune).",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "remoto": { "type": "string", "default": "origin", "description": "Nome do remoto (padrão origin)." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_pull",
            "Trazer do remoto",
            "Traz e integra atualizações do remoto na branch atual",
            "Traz novidades do remoto na branch atual. modo ff-only (padrão) ou merge (em conflito devolve a lista de arquivos).",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "remoto": { "type": "string", "description": "Nome do remoto." },
                    "branch": { "type": "string", "description": "Branch remota." },
                    "modo": { "type": "string", "enum": ["ff-only", "merge"], "default": "ff-only", "description": "Estratégia: ff-only ou merge." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_push",
            "Enviar para o remoto",
            "Envia commits da branch ou tag para o repositório remoto",
            "Envia a branch atual (ou informada) ou uma tag para o remoto. Nunca força nem apaga referências remotas.",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "remoto": { "type": "string", "default": "origin", "description": "Nome do remoto (padrão origin)." },
                    "branch": { "type": "string", "description": "Branch a enviar." },
                    "definir_upstream": { "type": "boolean", "description": "Define upstream (-u)." },
                    "tag": { "type": "string", "description": "Envia esta tag em vez de uma branch." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_merge",
            "Mesclar branch",
            "Mescla outra branch ou referência na branch atual",
            "Mescla origem na branch atual (git merge --no-edit). Em conflito devolve a lista de arquivos. abortar=true desfaz merge em andamento.",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "origem": { "type": "string", "description": "Branch, tag ou hash a mesclar." },
                    "mensagem": { "type": "string", "description": "Mensagem do commit de merge." },
                    "sem_ff": { "type": "boolean", "description": "Sempre cria commit de merge (--no-ff)." },
                    "abortar": { "type": "boolean", "description": "Aborta merge em andamento." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_revert",
            "Reverter commit",
            "Cria um commit desfazendo as alterações de um commit anterior",
            "Cria um commit novo desfazendo um commit anterior (git revert --no-edit). Para merges informe merge_pai.",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "commit": { "type": "string", "description": "Commit a reverter." },
                    "merge_pai": { "type": "integer", "minimum": 1, "description": "Número do pai principal para reverter merge (-m N)." },
                    "abortar": { "type": "boolean", "description": "Aborta revert em andamento." }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_stash",
            "Guardar alterações (stash)",
            "Guarda ou recupera alterações temporárias da worktree",
            "Guarda ou recupera alterações sem commitar (salvar, listar, mostrar, aplicar, pop). Não existe apagar.",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "acao": { "type": "string", "enum": ["salvar", "listar", "mostrar", "aplicar", "pop"], "description": "Ação do stash." },
                    "mensagem": { "type": "string", "description": "Descrição do stash (acao=salvar)." },
                    "incluir_nao_rastreados": { "type": "boolean", "description": "Inclui não rastreados (-u)." },
                    "indice": { "type": "integer", "minimum": 0, "description": "Posição do stash (padrão 0)." }
                }),
                &["repo", "acao"],
            ),
        ),
        tool(
            "git_tag",
            "Listar ou criar tags",
            "Lista ou cria tags anotadas no repositório",
            "Lista tags existentes ou cria uma tag anotada (git tag -a). Recusa tag já existente e não apaga tags.",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "acao": { "type": "string", "enum": ["listar", "criar"], "description": "listar ou criar." },
                    "nome": { "type": "string", "description": "Nome da nova tag." },
                    "commit": { "type": "string", "description": "Commit alvo (padrão HEAD)." },
                    "mensagem": { "type": "string", "description": "Mensagem da tag anotada." }
                }),
                &["repo", "acao"],
            ),
        ),
        tool(
            "git_clone",
            "Clonar repositório",
            "Clona um repositório remoto para uma pasta local",
            "Clona um repositório do GitHub ou Bitbucket para uma pasta nova (sem senha na URL).",
            "git/escrita",
            "externo",
            obj(
                json!({
                    "url": { "type": "string", "description": "URL do repositório (https ou ssh git@, sem senha)." },
                    "destino": { "type": "string", "description": "Caminho absoluto da nova pasta do clone." },
                    "branch": { "type": "string", "description": "Branch a clonar (--branch)." },
                    "profundidade": { "type": "integer", "minimum": 1, "maximum": 100000, "description": "Clone raso (--depth)." }
                }),
                &["url", "destino"],
            ),
        ),
        // -------------------------------------------------------------------
        // 9 tools de provedor — GitHub e Bitbucket (AIE-228)
        // -------------------------------------------------------------------
        tool(
            "git_pr_criar",
            "Abrir pull request",
            "Abre um novo pull request no GitHub ou Bitbucket",
            "Abre um pull request no GitHub ou Bitbucket. Confere com ls-remote se a branch origem está no remoto e avisa (sem bloquear) se fugir do gitflow. No Bitbucket close_source_branch é sempre false.",
            "git/pr",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "origem": { "type": "string", "description": "Branch de origem do PR." },
                    "destino": { "type": "string", "description": "Branch de destino do PR." },
                    "titulo": { "type": "string", "description": "Título do PR." },
                    "descricao": { "type": "string", "description": "Descrição em Markdown." },
                    "rascunho": { "type": "boolean", "default": false, "description": "Abre como rascunho." }
                }),
                &["repo", "origem", "destino", "titulo"],
            ),
        ),
        tool(
            "git_pr_listar",
            "Listar pull requests",
            "Lista pull requests abertos, mesclados ou recusados",
            "Lista os pull requests do repositório no GitHub ou Bitbucket, com filtro por estado, origem e destino.",
            "git/pr",
            "leitura",
            obj(
                json!({
                    "repo": repo_prop(),
                    "estado": { "type": "string", "enum": ["aberto", "mesclado", "fechado", "todos"], "default": "aberto" },
                    "origem": { "type": "string" },
                    "destino": { "type": "string" },
                    "limite": { "type": "integer", "minimum": 1, "maximum": 100, "default": 20 }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_pr_obter",
            "Ver um pull request",
            "Obtém detalhes completos de um pull request pelo número",
            "Mostra um pull request e, com incluir, os commits, o diff e os comentários.",
            "git/pr",
            "leitura",
            obj(
                json!({
                    "repo": repo_prop(),
                    "numero": { "type": "integer", "minimum": 1 },
                    "incluir": { "type": "array", "items": { "type": "string", "enum": ["commits", "diff", "comentarios"] } },
                    "max_bytes_diff": { "type": "integer", "minimum": 0 }
                }),
                &["repo", "numero"],
            ),
        ),
        tool(
            "git_pr_comentar",
            "Comentar um pull request",
            "Publica um comentário em um pull request existente",
            "Publica um comentário (Markdown) em um pull request no GitHub ou Bitbucket.",
            "git/pr",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "numero": { "type": "integer", "minimum": 1 },
                    "texto": { "type": "string" }
                }),
                &["repo", "numero", "texto"],
            ),
        ),
        tool(
            "git_pr_merge",
            "Mesclar pull request",
            "Faz o merge de um pull request aprovado",
            "Mescla um pull request aberto conferindo destino e título exatos (recusa com aprovacao_divergente se divergirem). Nunca apaga a branch de origem.",
            "git/pr",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "numero": { "type": "integer", "minimum": 1 },
                    "destino": { "type": "string" },
                    "titulo": { "type": "string" },
                    "estrategia": { "type": "string" },
                    "mensagem": { "type": "string" }
                }),
                &["repo", "numero", "destino", "titulo", "estrategia"],
            ),
        ),
        tool(
            "git_pipeline_status",
            "Estado dos pipelines",
            "Consulta status das execuções de pipeline e CI/CD",
            "Mostra os pipelines mais recentes (Bitbucket Pipelines ou GitHub Actions) com estado normalizado e steps.",
            "git/pr",
            "leitura",
            obj(
                json!({
                    "repo": repo_prop(),
                    "branch": { "type": "string" },
                    "commit": { "type": "string" },
                    "numero_pr": { "type": "integer", "minimum": 1 },
                    "limite": { "type": "integer", "minimum": 1, "maximum": 20, "default": 5 }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_pipeline_aguardar",
            "Aguardar o pipeline terminar",
            "Espera o pipeline terminar e devolve o estado final e os steps que falharam",
            "Consulta periodicamente o pipeline até terminar (sucesso, falha, parado), estourar timeout_segundos ou ser cancelado.",
            "git/pr",
            "leitura",
            obj(
                json!({
                    "repo": repo_prop(),
                    "branch": { "type": "string" },
                    "commit": { "type": "string" },
                    "numero_pr": { "type": "integer", "minimum": 1 },
                    "pipeline": { "type": ["string", "integer"] },
                    "timeout_segundos": { "type": "integer", "minimum": 1, "maximum": 1800 },
                    "intervalo_segundos": { "type": "integer", "minimum": 1, "maximum": 120 }
                }),
                &["repo"],
            ),
        ),
        tool(
            "git_release_criar",
            "Publicar release no GitHub",
            "Publica uma nova release no GitHub com notas e anexos opcionais",
            "Publica uma release no GitHub para a tag informada e anexa arquivos de texto opcionais (ou apenas anexa com anexar_apenas=true).",
            "git/repo",
            "externo",
            obj(
                json!({
                    "repo": repo_prop(),
                    "tag": { "type": "string" },
                    "titulo": { "type": "string" },
                    "notas": { "type": "string" },
                    "gerar_notas": { "type": "boolean", "default": true },
                    "alvo": { "type": "string" },
                    "rascunho": { "type": "boolean", "default": false },
                    "prerelease": { "type": "boolean", "default": false },
                    "arquivos": { "type": "array", "items": { "type": "string" } },
                    "anexar_apenas": { "type": "boolean" }
                }),
                &["repo", "tag"],
            ),
        ),
        tool(
            "git_repo_criar",
            "Criar repositório no GitHub",
            "Cria um novo repositório no GitHub e configura remoto opcional",
            "Cria um novo repositório no GitHub e opcionalmente adiciona o remoto a um clone local.",
            "git/repo",
            "externo",
            obj(
                json!({
                    "nome": { "type": "string" },
                    "privado": { "type": "boolean" },
                    "descricao": { "type": "string" },
                    "dono": { "type": "string" },
                    "repo": { "type": "string" },
                    "nome_remoto": { "type": "string" }
                }),
                &["nome", "privado"],
            ),
        ),
        // -------------------------------------------------------------------
        // 4 tools de histórico do projeto (AIE-228)
        // -------------------------------------------------------------------
        tool(
            "git_registrar_evento",
            "Registrar evento do projeto",
            "Grava evento de desenvolvimento em nota do cofre",
            "Grava um evento de desenvolvimento (commit, push, branch, pr ou deploy) como nota em Eventos do projeto, de forma idempotente.",
            "git/registro",
            "cofre",
            obj(
                json!({
                    "projeto": projeto_prop(),
                    "tipo": { "type": "string", "enum": ["commit", "push", "branch", "pr", "deploy"] },
                    "titulo": { "type": "string" },
                    "branch": { "type": "string" },
                    "hash": { "type": "string" },
                    "url": { "type": "string" },
                    "numero": { "type": "integer", "minimum": 1 },
                    "estado": { "type": "string" },
                    "ambiente": { "type": "string" },
                    "detalhes": { "type": "string" }
                }),
                &["projeto", "tipo", "titulo"],
            ),
        ),
        tool(
            "git_changelog",
            "Changelog de release",
            "Gera nota de changelog entre duas referências do git",
            "Grava a nota de changelog de uma release do projeto (pasta Changelogs, tag dev/changelog), agrupando por PR mesclado e commits.",
            "git/registro",
            "cofre",
            obj(
                json!({
                    "projeto": projeto_prop(),
                    "desde": { "type": "string" },
                    "ate": { "type": "string" },
                    "versao": { "type": "string" }
                }),
                &["projeto"],
            ),
        ),
        tool(
            "git_graph",
            "Grafo do repositório",
            "Desenha o grafo visual de commits e branches do projeto",
            "Desenha o grafo de commits de um projeto em texto, arquivo SVG (Anexos) ou SVG direto na resposta.",
            "git/leitura",
            "leitura",
            obj(
                json!({
                    "projeto": projeto_prop(),
                    "branch": { "type": "string" },
                    "hash": { "type": "string" },
                    "limite": { "type": "integer", "minimum": 1, "maximum": 500 },
                    "formato": { "type": "string", "enum": ["texto", "arquivo", "svg"], "default": "texto" }
                }),
                &["projeto"],
            ),
        ),
        tool(
            "git_sync",
            "Sincronizar o histórico",
            "Sincroniza histórico do repositório local e remoto no cofre",
            "Lê o repositório do projeto (ou todos os projetos com clone) e grava notas para novos commits, pushes, branches e, com remoto=true, PRs e deploys.",
            "git/escrita",
            "cofre",
            obj(
                json!({
                    "projeto": { "type": "string" },
                    "remoto": { "type": "boolean" }
                }),
                &[],
            ),
        ),
    ]
}
