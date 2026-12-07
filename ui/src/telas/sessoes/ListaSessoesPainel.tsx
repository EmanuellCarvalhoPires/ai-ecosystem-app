import { useCallback, useEffect, useMemo, useState, type MouseEvent } from "react";
import {
  BotMessageSquare,
  ChevronDown,
  ChevronRight,
  Copy,
  CornerDownRight,
  RefreshCw,
  Search,
} from "lucide-react";
import { mensagemDeErro } from "../../api";
import { AgentBadge } from "../../componentes/AgentBadge";
import { caminhoAbsoluto } from "../../arquivos/arvore";
import { MenuContexto, type ItemMenu } from "../../casca/MenuContexto";
import { formatarMomento } from "../../formatos";
import { navegarPorSetas } from "../comum/navegacaoLista";
import { avisar } from "../comum/avisos";
import { PopoverAgentes } from "../kanban/PopoverAgentes";
import { cofreCaminho } from "../../navegacao/apiNavegacao";
import { sessaoCaminho, sessaoNotaLog, type ResumoSessao } from "./apiSessoes";
import { SeloIaLocalLista } from "./SeloIaLocal";
import "./sessoes.css";
import {
  carregarListaSessoes,
  carregarMaisSessoes,
  chaveDaSessao,
  definirFiltroSessoes,
  escolherSessao,
  useEstadoSessoes,
} from "./estadoSessoes";
import {
  FILTRO_SESSOES_VAZIO,
  TETO_LISTA_SESSOES,
  agruparArvoreSessoes,
  contarPorOrigem,
  filtrarSessoes,
  filtroSessoesAtivo,
  idCurto,
  legendaDaSessao,
  montarArvoreSessoes,
  montarPromptLogSessao,
  pastaDoProjeto,
  rotuloTipoFilha,
  textoContadorSessoes,
  type NoSessao,
  type OrigemSessao,
  type PeriodoSessao,
} from "./sessoes";

const ORIGENS: readonly { valor: OrigemSessao; rotulo: string }[] = [
  { valor: "todas", rotulo: "Todas" },
  { valor: "claude", rotulo: "Claude Code" },
  { valor: "antigravity", rotulo: "Antigravity" },
  { valor: "grok", rotulo: "Grok Build" },
  { valor: "ia-local", rotulo: "IA local" },
  { valor: "automaticas", rotulo: "Automáticas" },
];

const PERIODOS: readonly { valor: PeriodoSessao; rotulo: string; titulo: string }[] = [
  { valor: "todo", rotulo: "Tudo", titulo: "Todo o período" },
  { valor: "hoje", rotulo: "Hoje", titulo: "Hoje" },
  { valor: "7dias", rotulo: "7 dias", titulo: "Últimos 7 dias" },
];

/** Copia o caminho absoluto do arquivo de log da sessão e avisa o resultado. */
async function copiarCaminhoAbsolutoLog(sessao: ResumoSessao): Promise<void> {
  try {
    const caminho = await sessaoCaminho(sessao.agente, sessao.id);
    await navigator.clipboard.writeText(caminho);
    avisar("Caminho absoluto do log copiado.");
  } catch (e: unknown) {
    avisar(`Não foi possível copiar o caminho do log: ${mensagemDeErro(e)}`, { tipo: "erro" });
  }
}

/** Texto do envio ao agente: caminho absoluto do log (e da nota de log, se houver). */
async function montarPromptDoLog(sessao: ResumoSessao): Promise<string> {
  const caminho = await sessaoCaminho(sessao.agente, sessao.id);
  const notaRelativa = await sessaoNotaLog(sessao.id).catch(() => null);
  let caminhoNota: string | null = null;
  if (notaRelativa) {
    caminhoNota = await cofreCaminho()
      .then((pasta) => caminhoAbsoluto(pasta, notaRelativa))
      .catch(() => null);
  }
  return montarPromptLogSessao(sessao.titulo, caminho, caminhoNota);
}

/** Hora ou data e hora da última modificação da sessão. */
function momentoDaSessao(sessao: ResumoSessao): string {
  return formatarMomento(new Date(sessao.mtime_ms).toISOString());
}

/** Menu de botão direito aberto sobre uma sessão (log), no ponto do clique. */
interface PontoMenuSessao {
  x: number;
  y: number;
  sessao: ResumoSessao;
}

/** Linha da sessão principal na árvore lateral (componente SessionTree). */
function ItemSessaoPrincipal({
  no,
  escolhida,
  andamento,
  expandido,
  aoAlternarFilhas,
  aoEscolher,
  aoMenuContexto,
}: {
  no: NoSessao;
  escolhida: string | null;
  andamento: boolean;
  expandido: boolean;
  aoAlternarFilhas: () => void;
  aoEscolher: (chave: string) => void;
  aoMenuContexto: (evento: MouseEvent, sessao: ResumoSessao) => void;
}) {
  const { sessao, filhas } = no;
  const chave = chaveDaSessao(sessao);
  const selecionada = chave === escolhida;
  const momento = momentoDaSessao(sessao);
  const pasta = pastaDoProjeto(sessao.cwd);
  const meta = legendaDaSessao(sessao, momento);
  const temFilhas = filhas.length > 0;

  return (
    <div className="sessao-arvore-bloco">
      <div
        className={selecionada ? "sessao-arvore-linha is-selecionada" : "sessao-arvore-linha"}
        onContextMenu={(e) => aoMenuContexto(e, sessao)}
      >
        <button
          type="button"
          className="item-lista-modulo item-sessao sessao-arvore-botao"
          aria-current={selecionada ? "true" : undefined}
          title={`${sessao.titulo}\n${meta}`}
          onClick={() => aoEscolher(chave)}
        >
          <span className="sessao-arvore-selo">
            <AgentBadge agente={sessao.agente} tamanho={24} decorativo />
            {andamento && <span className="sessao-ponto-vivo" aria-hidden="true" />}
          </span>
          <span className="texto-item">
            <span className="item-sessao-topo">
              <strong className="item-sessao-titulo">{sessao.titulo}</strong>
              {andamento && <span className="sessao-rotulo-vivo">Ao vivo</span>}
            </span>
            <span className="sessao-arvore-meta">
              <span className="sessao-momento">{momento}</span>
              {sessao.agente === "ia-local" ? (
                sessao.ia_local && <SeloIaLocalLista info={sessao.ia_local} />
              ) : (
                <span className="sessao-pill-projeto">{pasta ?? idCurto(sessao.id)}</span>
              )}
              {sessao.tipo_filha && (
                <span className="sessao-selo-tipo">{rotuloTipoFilha(sessao.tipo_filha)}</span>
              )}
            </span>
          </span>
        </button>

        {temFilhas && (
          <button
            type="button"
            className="sessao-contador-filhas"
            aria-expanded={expandido}
            aria-label={
              expandido
                ? `Recolher ${filhas.length} ${filhas.length === 1 ? "sessão derivada" : "sessões derivadas"}`
                : `Expandir ${filhas.length} ${filhas.length === 1 ? "sessão derivada" : "sessões derivadas"}`
            }
            title={`${filhas.length} ${filhas.length === 1 ? "derivada" : "derivadas"} (subagentes, forks e laterais)`}
            onClick={(e) => {
              e.stopPropagation();
              aoAlternarFilhas();
            }}
          >
            {expandido ? (
              <ChevronDown size={13} strokeWidth={1.75} aria-hidden />
            ) : (
              <ChevronRight size={13} strokeWidth={1.75} aria-hidden />
            )}
            <span>{filhas.length}</span>
          </button>
        )}
      </div>

      {temFilhas && expandido && (
        <div className="sessao-filhas-lista" role="group" aria-label={`Derivadas de ${sessao.titulo}`}>
          {filhas.map((filha) => {
            const chaveFilha = chaveDaSessao(filha);
            const filhaSelecionada = chaveFilha === escolhida;
            const momentoFilha = momentoDaSessao(filha);
            const rotuloTipo = rotuloTipoFilha(filha.tipo_filha);
            return (
              <button
                key={chaveFilha}
                type="button"
                className={
                  filhaSelecionada
                    ? "item-lista-modulo item-sessao sessao-filha is-selecionada"
                    : "item-lista-modulo item-sessao sessao-filha"
                }
                aria-current={filhaSelecionada ? "true" : undefined}
                title={`${filha.titulo}\n${rotuloTipo} · ${momentoFilha}`}
                onClick={() => aoEscolher(chaveFilha)}
                onContextMenu={(e) => aoMenuContexto(e, filha)}
              >
                <CornerDownRight
                  size={13}
                  strokeWidth={1.75}
                  className="sessao-filha-seta"
                  aria-hidden
                />
                <span className="texto-item">
                  <strong className="item-sessao-titulo">{filha.titulo}</strong>
                  <span className="sessao-arvore-meta">
                    <span>{momentoFilha}</span>
                    <span className="sessao-selo-tipo">{rotuloTipo}</span>
                  </span>
                </span>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

/** Lista em árvore de sessões com busca e filtros no painel esquerdo (Logs de Sessão). */
export function ListaSessoesPainel() {
  const { lista, erroLista, atualizando, agoraMs, limite, filtro, escolhida } = useEstadoSessoes();
  const [expandidos, setExpandidos] = useState<Record<string, boolean>>({});
  const [menu, setMenu] = useState<PontoMenuSessao | null>(null);
  const [agentes, setAgentes] = useState<PontoMenuSessao | null>(null);

  // Garante uma carga inicial caso o painel seja montado antes da aba responder.
  useEffect(() => {
    if (lista === null && !atualizando && erroLista === null) {
      carregarListaSessoes();
    }
  }, [lista, atualizando, erroLista]);

  const contagem = useMemo(() => contarPorOrigem(lista ?? []), [lista]);
  const filtradas = useMemo(() => filtrarSessoes(lista ?? [], filtro, agoraMs), [lista, filtro, agoraMs]);
  const arvore = useMemo(
    () => montarArvoreSessoes(lista ?? [], filtradas, filtro.texto.trim() === ""),
    [lista, filtradas, filtro.texto],
  );
  const grupos = useMemo(() => agruparArvoreSessoes(arvore, agoraMs), [arvore, agoraMs]);
  const filtrando = filtroSessoesAtivo(filtro);

  function estaExpandido(no: NoSessao): boolean {
    const chave = chaveDaSessao(no.sessao);
    if (chave in expandidos) return Boolean(expandidos[chave]);
    // Abre automaticamente quando uma filha está selecionada ou casou com a busca textual.
    if (escolhida && no.filhas.some((f) => chaveDaSessao(f) === escolhida)) return true;
    if (filtro.texto.trim() !== "" && no.filhaCorrespondeu) return true;
    return false;
  }

  function alternarFilhas(no: NoSessao) {
    const chave = chaveDaSessao(no.sessao);
    const atual = estaExpandido(no);
    setExpandidos((prev) => ({ ...prev, [chave]: !atual }));
  }

  function abrirMenuContexto(evento: MouseEvent, sessao: ResumoSessao) {
    evento.preventDefault();
    evento.stopPropagation();
    setAgentes(null);
    setMenu({ x: evento.clientX, y: evento.clientY, sessao });
  }

  const fecharMenu = useCallback(() => setMenu(null), []);
  const fecharAgentes = useCallback(() => setAgentes(null), []);
  const ancoraAgentes = useCallback(
    () => ({ x: agentes?.x ?? 0, y: agentes?.y ?? 0 }),
    [agentes?.x, agentes?.y],
  );

  function itensDoMenu(sessao: ResumoSessao, x: number, y: number): ItemMenu[] {
    return [
      {
        id: "copiar-caminho-absoluto",
        rotulo: "Copiar caminho absoluto",
        icone: Copy,
        acao: () => void copiarCaminhoAbsolutoLog(sessao),
      },
      {
        id: "agents",
        rotulo: "Agents",
        icone: BotMessageSquare,
        acao: () => setAgentes({ x, y, sessao }),
      },
    ];
  }

  function renderizarGrupo(titulo: string, itens: NoSessao[], andamento: boolean) {
    if (itens.length === 0) return null;
    return (
      <section aria-label={titulo}>
        <h2 className="titulo-grupo-sessoes">
          <span>{titulo}</span>
          <span className="contagem">{itens.length}</span>
        </h2>
        {itens.map((no) => {
          const chave = chaveDaSessao(no.sessao);
          return (
            <ItemSessaoPrincipal
              key={chave}
              no={no}
              escolhida={escolhida}
              andamento={andamento}
              expandido={estaExpandido(no)}
              aoAlternarFilhas={() => alternarFilhas(no)}
              aoEscolher={escolherSessao}
              aoMenuContexto={abrirMenuContexto}
            />
          );
        })}
      </section>
    );
  }

  return (
    <div className="painel-sessoes painel-modulo">
      <div className="painel-sessoes-topo">
        <div className="painel-sessoes-cabecalho painel-modulo-cabecalho">
          <span className="rotulo-painel">Logs de Sessão</span>
          <button
            type="button"
            className="botao-painel"
            aria-label="Atualizar sessões"
            title="Atualizar sessões"
            disabled={atualizando}
            onClick={() => carregarListaSessoes()}
          >
            <RefreshCw className={atualizando ? "icone-sm sessoes-girando" : "icone-sm"} strokeWidth={1.75} aria-hidden />
          </button>
        </div>

        <div className="painel-sessoes-filtros" role="search">
          <label className="filtro-menu sessoes-busca">
            <Search className="icone-sm" strokeWidth={1.75} aria-hidden />
            <input
              type="search"
              placeholder="Buscar título, pasta ou id"
              aria-label="Buscar sessões"
              value={filtro.texto}
              onChange={(e) => definirFiltroSessoes({ ...filtro, texto: e.target.value })}
            />
          </label>

          <div className="sessoes-origem-grade" role="group" aria-label="Origem da sessão">
            {ORIGENS.map((o) => (
              <button
                key={o.valor}
                type="button"
                className="sessoes-filtro-botao"
                aria-pressed={filtro.origem === o.valor}
                title={o.rotulo}
                onClick={() => definirFiltroSessoes({ ...filtro, origem: o.valor })}
              >
                <span className="sessoes-filtro-rotulo">{o.rotulo}</span>
                <span className="sessoes-filtro-contagem">{contagem[o.valor]}</span>
              </button>
            ))}
          </div>

          <div className="sessoes-periodo-grade" role="group" aria-label="Período">
            {PERIODOS.map((p) => (
              <button
                key={p.valor}
                type="button"
                className="sessoes-periodo-botao"
                aria-pressed={filtro.periodo === p.valor}
                title={p.titulo}
                aria-label={p.titulo}
                onClick={() => definirFiltroSessoes({ ...filtro, periodo: p.valor })}
              >
                {p.rotulo}
              </button>
            ))}
          </div>

          {lista && (
            <p className="legenda painel-sessoes-status" role="status">
              <span>{textoContadorSessoes(filtradas.length, lista.length, limite)}</span>
              {filtrando && (
                <button
                  type="button"
                  className="link-limpar"
                  onClick={() => definirFiltroSessoes(FILTRO_SESSOES_VAZIO)}
                >
                  Limpar
                </button>
              )}
            </p>
          )}
        </div>
      </div>

      {erroLista && (
        <p className="painel-erro" role="alert">
          <span>{erroLista}</span>
        </p>
      )}

      <div className="painel-sessoes-lista" onKeyDown={(e) => navegarPorSetas(e, "button.item-sessao")}>
        {lista === null && erroLista === null && (
          <p className="legenda" role="status">
            Carregando sessões...
          </p>
        )}
        {renderizarGrupo("Em andamento", grupos.emAndamento, true)}
        {renderizarGrupo("Hoje", grupos.hoje, false)}
        {renderizarGrupo("Ontem", grupos.ontem, false)}
        {renderizarGrupo("Esta semana", grupos.estaSemana, false)}
        {renderizarGrupo("Anteriores", grupos.anteriores, false)}
        {lista && lista.length >= limite && limite < TETO_LISTA_SESSOES && (
          <button type="button" className="botao sessoes-carregar-mais" onClick={carregarMaisSessoes}>
            Carregar mais
          </button>
        )}
        {lista && lista.length === 0 && <p className="legenda">Nenhuma sessão nos últimos 30 dias.</p>}
        {lista && lista.length > 0 && arvore.length === 0 && (
          <div className="sessoes-vazio-filtrado">
            <p className="legenda">Nenhuma sessão corresponde aos filtros.</p>
            <button
              type="button"
              className="botao"
              onClick={() => definirFiltroSessoes(FILTRO_SESSOES_VAZIO)}
            >
              Limpar filtros
            </button>
          </div>
        )}
      </div>

      {menu && (
        <MenuContexto x={menu.x} y={menu.y} itens={itensDoMenu(menu.sessao, menu.x, menu.y)} aoFechar={fecharMenu} />
      )}
      {agentes && (
        <PopoverAgentes
          key={chaveDaSessao(agentes.sessao)}
          obterAncora={ancoraAgentes}
          obterPrompt={() => montarPromptDoLog(agentes.sessao)}
          rotuloAcessivel="Enviar log para Agents"
          aoFechar={fecharAgentes}
        />
      )}
    </div>
  );
}
