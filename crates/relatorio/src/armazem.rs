//! Banco local do relatório (`relatorio\relatorio.sqlite`): pedidos das conversas já mascarados,
//! mensagens de modelo já contadas (para não somar tokens duas vezes), arquivos de sessão já lidos
//! e eventos de uso do app por dia. Não segue a retenção de 90 dias do banco de uso.

use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS pedidos (
    agente TEXT NOT NULL,
    sessao TEXT NOT NULL,
    indice INTEGER NOT NULL,
    tipo TEXT NOT NULL,
    sessao_pai TEXT,
    projeto TEXT,
    inicio TEXT NOT NULL,
    fim TEXT NOT NULL,
    duracao_s INTEGER NOT NULL,
    modelo TEXT,
    texto_pedido TEXT,
    trecho_resposta TEXT,
    tokens_informados INTEGER NOT NULL,
    tokens_entrada INTEGER,
    tokens_saida INTEGER,
    tokens_cache_criacao INTEGER,
    tokens_cache_leitura INTEGER,
    respostas_modelo INTEGER NOT NULL,
    tools_detalhadas INTEGER NOT NULL,
    tools_total INTEGER,
    tools_ai_ecosystem INTEGER,
    tools_erros INTEGER,
    buscas INTEGER,
    tools_nomes TEXT,
    economia_bytes_estimada INTEGER,
    economia_tokens_estimada INTEGER,
    chamadas_com_economia INTEGER NOT NULL,
    PRIMARY KEY (agente, sessao, indice)
);
CREATE INDEX IF NOT EXISTS idx_pedidos_inicio ON pedidos (inicio);
CREATE TABLE IF NOT EXISTS mensagens_contadas (
    id TEXT PRIMARY KEY,
    agente TEXT NOT NULL,
    sessao TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS arquivos_processados (
    caminho TEXT PRIMARY KEY,
    mtime_ms INTEGER NOT NULL,
    tamanho INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS eventos_diarios (
    dia TEXT NOT NULL,
    tipo TEXT NOT NULL,
    chave TEXT NOT NULL,
    total INTEGER NOT NULL,
    PRIMARY KEY (dia, tipo, chave)
);
";

/// Um pedido (turno) de uma conversa com IA, como entra no relatório.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Pedido {
    /// `claude` ou `antigravity`.
    pub agente: String,
    /// Id da sessão (o mesmo nome do arquivo de log do agente).
    pub sessao: String,
    /// Posição do pedido na sessão, a partir de 0.
    pub indice: i64,
    /// `pedido` (feito pela pessoa) ou `subagente` (tarefa que a IA passou a um subagente).
    pub tipo: String,
    pub sessao_pai: Option<String>,
    /// Nome da pasta em que a conversa rodou (só o último trecho do caminho, mascarado).
    pub projeto: Option<String>,
    pub inicio: String,
    pub fim: String,
    pub duracao_s: i64,
    pub modelo: Option<String>,
    /// Texto do pedido, mascarado. Vazio quando a exportação não inclui as conversas.
    pub texto_pedido: Option<String>,
    /// Trecho curto da última resposta, mascarado.
    pub trecho_resposta: Option<String>,
    /// O agente gravou o uso de tokens deste pedido.
    pub tokens_informados: bool,
    pub tokens_entrada: Option<i64>,
    pub tokens_saida: Option<i64>,
    pub tokens_cache_criacao: Option<i64>,
    pub tokens_cache_leitura: Option<i64>,
    /// Quantas respostas distintas do modelo (chamadas de API) o pedido teve.
    pub respostas_modelo: i64,
    /// O log do agente trouxe as chamadas de tools deste pedido.
    pub tools_detalhadas: bool,
    pub tools_total: Option<i64>,
    pub tools_ai_ecosystem: Option<i64>,
    pub tools_erros: Option<i64>,
    pub buscas: Option<i64>,
    /// Quantas vezes cada tool foi chamada (só nomes, nunca argumentos).
    pub tools_nomes: BTreeMap<String, i64>,
    /// Estimativa (não medida) de bytes poupados pelas leituras parciais; vazia quando não deu
    /// para estimar.
    pub economia_bytes_estimada: Option<i64>,
    /// Estimativa (não medida) de tokens poupados; vazia quando não deu para estimar.
    pub economia_tokens_estimada: Option<i64>,
    pub chamadas_com_economia: i64,
}

/// Um pedido e o uso de tokens de cada mensagem do modelo dele (id da mensagem e uso).
pub type PedidoComUso = (Pedido, Vec<(String, UsoMensagem)>);

/// Total de um evento de uso do app num dia.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EventoDiario {
    pub dia: String,
    pub tipo: String,
    pub chave: String,
    pub total: i64,
}

/// Banco do relatório. A conexão não é Sync: não segure através de um `.await`.
pub struct Armazem {
    conexao: Connection,
}

fn texto_erro(erro: rusqlite::Error) -> String {
    format!("Banco do relatório: {erro}")
}

impl Armazem {
    /// Abre (ou cria) o banco.
    pub fn abrir(caminho: &Path) -> Result<Self, String> {
        if let Some(pai) = caminho.parent() {
            std::fs::create_dir_all(pai).map_err(|e| e.to_string())?;
        }
        let conexao = Connection::open(caminho).map_err(texto_erro)?;
        conexao.execute_batch(ESQUEMA).map_err(texto_erro)?;
        Ok(Self { conexao })
    }

    /// Soma `quantidade` num evento do dia (ex.: `modulo`/`kanban`, `tempo_ativo`/`minutos`).
    pub fn somar_evento(
        &self,
        dia: &str,
        tipo: &str,
        chave: &str,
        quantidade: i64,
    ) -> Result<(), String> {
        self.conexao
            .execute(
                "INSERT INTO eventos_diarios (dia, tipo, chave, total) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (dia, tipo, chave) DO UPDATE SET total = total + excluded.total",
                params![dia, tipo, chave, quantidade],
            )
            .map_err(texto_erro)?;
        Ok(())
    }

    /// Todos os eventos, do dia mais antigo ao mais novo.
    pub fn listar_eventos(&self) -> Result<Vec<EventoDiario>, String> {
        let mut consulta = self
            .conexao
            .prepare(
                "SELECT dia, tipo, chave, total FROM eventos_diarios ORDER BY dia, tipo, chave",
            )
            .map_err(texto_erro)?;
        let linhas = consulta
            .query_map([], |l| {
                Ok(EventoDiario {
                    dia: l.get(0)?,
                    tipo: l.get(1)?,
                    chave: l.get(2)?,
                    total: l.get(3)?,
                })
            })
            .map_err(texto_erro)?;
        linhas
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(texto_erro)
    }

    /// Indica se o arquivo já foi lido com o mesmo carimbo (data e tamanho).
    pub fn arquivo_igual(
        &self,
        caminho: &str,
        mtime_ms: u64,
        tamanho: u64,
    ) -> Result<bool, String> {
        let atual: Option<(i64, i64)> = self
            .conexao
            .query_row(
                "SELECT mtime_ms, tamanho FROM arquivos_processados WHERE caminho = ?1",
                params![caminho],
                |l| Ok((l.get(0)?, l.get(1)?)),
            )
            .optional()
            .map_err(texto_erro)?;
        Ok(atual == Some((mtime_ms as i64, tamanho as i64)))
    }

    /// Troca os pedidos de uma sessão pelos novos, numa transação, e marca o arquivo como lido.
    /// As mensagens de modelo que outra sessão já contou (fork, conversa lateral) ficam fora da
    /// soma de tokens: `uso_por_mensagem` traz, por pedido, o id de cada mensagem e o uso dela.
    pub fn substituir_sessao(
        &mut self,
        agente: &str,
        sessao: &str,
        pedidos: Vec<PedidoComUso>,
        arquivo: Option<(&str, u64, u64)>,
    ) -> Result<usize, String> {
        let tx = self.conexao.transaction().map_err(texto_erro)?;
        tx.execute(
            "DELETE FROM pedidos WHERE agente = ?1 AND sessao = ?2",
            params![agente, sessao],
        )
        .map_err(texto_erro)?;
        let mut gravados = 0;
        for (mut pedido, mensagens) in pedidos {
            let mut soma = UsoMensagem::default();
            let mut contadas = 0;
            for (id, uso) in &mensagens {
                let dono: Option<String> = tx
                    .query_row(
                        "SELECT sessao FROM mensagens_contadas WHERE id = ?1",
                        params![id],
                        |l| l.get(0),
                    )
                    .optional()
                    .map_err(texto_erro)?;
                match dono {
                    Some(outra) if outra != sessao => continue,
                    Some(_) => {}
                    None => {
                        tx.execute(
                            "INSERT INTO mensagens_contadas (id, agente, sessao) VALUES (?1, ?2, ?3)",
                            params![id, agente, sessao],
                        )
                        .map_err(texto_erro)?;
                    }
                }
                soma.somar(uso);
                contadas += 1;
            }
            pedido.respostas_modelo = contadas;
            if pedido.tokens_informados {
                pedido.tokens_entrada = Some(soma.entrada);
                pedido.tokens_saida = Some(soma.saida);
                pedido.tokens_cache_criacao = Some(soma.cache_criacao);
                pedido.tokens_cache_leitura = Some(soma.cache_leitura);
            }
            inserir_pedido(&tx, &pedido)?;
            gravados += 1;
        }
        if let Some((caminho, mtime, tamanho)) = arquivo {
            tx.execute(
                "INSERT OR REPLACE INTO arquivos_processados (caminho, mtime_ms, tamanho) \
                 VALUES (?1, ?2, ?3)",
                params![caminho, mtime as i64, tamanho as i64],
            )
            .map_err(texto_erro)?;
        }
        tx.commit().map_err(texto_erro)?;
        Ok(gravados)
    }

    /// Todos os pedidos, do mais antigo ao mais novo.
    pub fn listar_pedidos(&self) -> Result<Vec<Pedido>, String> {
        let mut consulta = self
            .conexao
            .prepare(
                "SELECT agente, sessao, indice, tipo, sessao_pai, projeto, inicio, fim, duracao_s, \
                 modelo, texto_pedido, trecho_resposta, tokens_informados, tokens_entrada, \
                 tokens_saida, tokens_cache_criacao, tokens_cache_leitura, respostas_modelo, \
                 tools_detalhadas, tools_total, tools_ai_ecosystem, tools_erros, buscas, \
                 tools_nomes, economia_bytes_estimada, economia_tokens_estimada, \
                 chamadas_com_economia FROM pedidos ORDER BY inicio, agente, sessao, indice",
            )
            .map_err(texto_erro)?;
        let linhas = consulta
            .query_map([], |l| {
                let nomes: Option<String> = l.get(23)?;
                Ok(Pedido {
                    agente: l.get(0)?,
                    sessao: l.get(1)?,
                    indice: l.get(2)?,
                    tipo: l.get(3)?,
                    sessao_pai: l.get(4)?,
                    projeto: l.get(5)?,
                    inicio: l.get(6)?,
                    fim: l.get(7)?,
                    duracao_s: l.get(8)?,
                    modelo: l.get(9)?,
                    texto_pedido: l.get(10)?,
                    trecho_resposta: l.get(11)?,
                    tokens_informados: l.get::<_, i64>(12)? != 0,
                    tokens_entrada: l.get(13)?,
                    tokens_saida: l.get(14)?,
                    tokens_cache_criacao: l.get(15)?,
                    tokens_cache_leitura: l.get(16)?,
                    respostas_modelo: l.get(17)?,
                    tools_detalhadas: l.get::<_, i64>(18)? != 0,
                    tools_total: l.get(19)?,
                    tools_ai_ecosystem: l.get(20)?,
                    tools_erros: l.get(21)?,
                    buscas: l.get(22)?,
                    tools_nomes: nomes
                        .and_then(|t| serde_json::from_str(&t).ok())
                        .unwrap_or_default(),
                    economia_bytes_estimada: l.get(24)?,
                    economia_tokens_estimada: l.get(25)?,
                    chamadas_com_economia: l.get(26)?,
                })
            })
            .map_err(texto_erro)?;
        linhas
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(texto_erro)
    }

    /// Quantos pedidos estão guardados.
    pub fn contar_pedidos(&self) -> Result<i64, String> {
        self.conexao
            .query_row("SELECT COUNT(*) FROM pedidos", [], |l| l.get(0))
            .map_err(texto_erro)
    }
}

/// Uso de tokens de uma mensagem do modelo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UsoMensagem {
    pub entrada: i64,
    pub saida: i64,
    pub cache_criacao: i64,
    pub cache_leitura: i64,
}

impl UsoMensagem {
    fn somar(&mut self, outro: &UsoMensagem) {
        self.entrada += outro.entrada;
        self.saida += outro.saida;
        self.cache_criacao += outro.cache_criacao;
        self.cache_leitura += outro.cache_leitura;
    }
}

fn inserir_pedido(tx: &rusqlite::Transaction<'_>, p: &Pedido) -> Result<(), String> {
    let nomes = serde_json::to_string(&p.tools_nomes).map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR REPLACE INTO pedidos (agente, sessao, indice, tipo, sessao_pai, projeto, inicio, \
         fim, duracao_s, modelo, texto_pedido, trecho_resposta, tokens_informados, tokens_entrada, \
         tokens_saida, tokens_cache_criacao, tokens_cache_leitura, respostas_modelo, \
         tools_detalhadas, tools_total, tools_ai_ecosystem, tools_erros, buscas, tools_nomes, \
         economia_bytes_estimada, economia_tokens_estimada, chamadas_com_economia) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, \
         ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27)",
        params![
            p.agente,
            p.sessao,
            p.indice,
            p.tipo,
            p.sessao_pai,
            p.projeto,
            p.inicio,
            p.fim,
            p.duracao_s,
            p.modelo,
            p.texto_pedido,
            p.trecho_resposta,
            i64::from(p.tokens_informados),
            p.tokens_entrada,
            p.tokens_saida,
            p.tokens_cache_criacao,
            p.tokens_cache_leitura,
            p.respostas_modelo,
            i64::from(p.tools_detalhadas),
            p.tools_total,
            p.tools_ai_ecosystem,
            p.tools_erros,
            p.buscas,
            nomes,
            p.economia_bytes_estimada,
            p.economia_tokens_estimada,
            p.chamadas_com_economia,
        ],
    )
    .map_err(texto_erro)?;
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pedido(sessao: &str, indice: i64) -> Pedido {
        Pedido {
            agente: "claude".to_string(),
            sessao: sessao.to_string(),
            indice,
            tipo: "pedido".to_string(),
            inicio: "2026-11-20T10:00:00Z".to_string(),
            fim: "2026-11-20T10:01:00Z".to_string(),
            tokens_informados: true,
            ..Default::default()
        }
    }

    fn uso(n: i64) -> UsoMensagem {
        UsoMensagem {
            entrada: n,
            saida: n,
            cache_criacao: 0,
            cache_leitura: 0,
        }
    }

    #[test]
    fn mensagem_contada_noutra_sessao_nao_soma_de_novo() {
        let pasta = tempfile::tempdir().unwrap();
        let mut armazem = Armazem::abrir(&pasta.path().join("r.sqlite")).unwrap();
        armazem
            .substituir_sessao(
                "claude",
                "a",
                vec![(
                    pedido("a", 0),
                    vec![("m1".into(), uso(10)), ("m2".into(), uso(5))],
                )],
                None,
            )
            .unwrap();
        // O fork "b" repete m1 e tem m3 própria.
        armazem
            .substituir_sessao(
                "claude",
                "b",
                vec![(
                    pedido("b", 0),
                    vec![("m1".into(), uso(10)), ("m3".into(), uso(1))],
                )],
                None,
            )
            .unwrap();
        // Reler "a" não perde nada nem duplica.
        armazem
            .substituir_sessao(
                "claude",
                "a",
                vec![(
                    pedido("a", 0),
                    vec![("m1".into(), uso(10)), ("m2".into(), uso(5))],
                )],
                Some(("x.jsonl", 1, 2)),
            )
            .unwrap();
        let pedidos = armazem.listar_pedidos().unwrap();
        assert_eq!(pedidos.len(), 2);
        let a = pedidos.iter().find(|p| p.sessao == "a").unwrap();
        let b = pedidos.iter().find(|p| p.sessao == "b").unwrap();
        assert_eq!(a.tokens_entrada, Some(15));
        assert_eq!(b.tokens_entrada, Some(1));
        assert_eq!(b.respostas_modelo, 1);
        assert!(armazem.arquivo_igual("x.jsonl", 1, 2).unwrap());
        assert!(!armazem.arquivo_igual("x.jsonl", 1, 3).unwrap());
    }

    #[test]
    fn eventos_somam_por_dia() {
        let pasta = tempfile::tempdir().unwrap();
        let armazem = Armazem::abrir(&pasta.path().join("r.sqlite")).unwrap();
        armazem
            .somar_evento("2026-11-20", "modulo", "kanban", 1)
            .unwrap();
        armazem
            .somar_evento("2026-11-20", "modulo", "kanban", 2)
            .unwrap();
        let eventos = armazem.listar_eventos().unwrap();
        assert_eq!(eventos.len(), 1);
        assert_eq!(eventos[0].total, 3);
    }
}
