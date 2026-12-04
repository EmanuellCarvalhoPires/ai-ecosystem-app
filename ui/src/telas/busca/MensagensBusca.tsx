import { useCallback, useId, useMemo, useState } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { ChevronRight, CircleAlert, Info, RotateCcw, Send, Square } from "lucide-react";
import { AgentBadge } from "../../componentes/AgentBadge";
import { BotaoCopiar } from "../../componentes/BotaoCopiar";
import type { Fonte, Motor, PassoAgente, RespostaBusca } from "./apiBusca";
import { AvisoLogBusca } from "./AvisoLogBusca";
import { CartaoAcao } from "./CartaoAcao";
import { dicaDeErro, infoMotor, marcarCitacoes, numeroDoLinkFonte } from "./estadoBusca";
import { FontesResposta, type PedidoFonte } from "./FontesResposta";
import { GrupoPassos } from "./GrupoPassos";
import { IconeBuscaIa } from "./IconeBuscaIa";
import { Recolhivel } from "./Recolhivel";

/** Uma pergunta e o que veio dela (resposta, etapas e passos enquanto carrega, ou erro). */
export interface Turno {
  id: string;
  pergunta: string;
  motor: Motor;
  momento: Date;
  /** Etapas em texto ("Consultando o cofre..."): servem de andamento quando não há passos de tool. */
  etapas: string[];
  /** Tools que o agente chamou, ao vivo e depois da resposta. */
  passos: PassoAgente[];
  carregando: boolean;
  resposta: RespostaBusca | null;
  erro: string | null;
  /** A pessoa parou a busca antes de terminar (não é erro). */
  parada: boolean;
}

function hora(momento: Date): string {
  return momento.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
}

/** Selo de quem respondeu: o ícone da busca para a IA local, o logo para as CLIs. */
function SeloMotor({ motor }: { motor: Motor }) {
  if (motor === "local") {
    return (
      <span className="busca-selo-ia" aria-hidden>
        <IconeBuscaIa className="icone-sm" />
      </span>
    );
  }
  return <AgentBadge agente={motor === "claude" ? "claude" : "antigravity"} tamanho={24} decorativo />;
}

/** Fase atual da busca para o indicador ("Buscando no cofre: AIE-61"), sem as reticências do fim. */
export function faseDaBusca(etapas: readonly string[]): string {
  const ultima = etapas[etapas.length - 1];
  if (ultima === undefined) return "Pensando";
  return ultima.replace(/(\.{3}|…)$/u, "").trim() || "Pensando";
}

/** O indicador que fica no lugar da resposta enquanto a busca roda. */
function Pensando({ etapas }: { etapas: readonly string[] }) {
  return (
    <div className="busca-pensando">
      <span className="busca-pulso" aria-hidden>
        <span />
        <span />
        <span />
      </span>
      <span className="busca-pensando-texto">{faseDaBusca(etapas)}</span>
    </div>
  );
}

/** "O que foi enviado para fora" e as buscas feitas, num dropdown discreto. */
function EnviadosParaFora({ resposta }: { resposta: RespostaBusca }) {
  const [aberto, setAberto] = useState(false);
  const id = useId();
  if (resposta.enviados.length === 0 && resposta.consultas.length === 0) return null;
  const titulo =
    resposta.enviados.length > 0 ? `O que foi enviado para fora (${resposta.enviados.length})` : "Como a busca foi feita";
  return (
    <section className="busca-enviados" aria-label={titulo}>
      <button type="button" className="busca-enviados-alternar" aria-expanded={aberto} aria-controls={id} onClick={() => setAberto((a) => !a)}>
        <ChevronRight className="icone-sm busca-seta" aria-hidden />
        {titulo}
      </button>
      <Recolhivel id={id} aberto={aberto}>
        <div className="busca-enviados-corpo">
          {resposta.consultas.length > 0 && (
            <div className="busca-detalhes-bloco">
              <span className="busca-acao-rotulo">Buscas feitas</span>
              <ul className="busca-consultas">
                {resposta.consultas.map((c, i) => (
                  <li key={`${i}-${c}`} className="mono">
                    {c}
                  </li>
                ))}
              </ul>
            </div>
          )}
          {resposta.enviados.map((e, i) => (
            <div key={`${e.destino}-${i}`} className="busca-detalhes-bloco">
              <span className="busca-acao-rotulo">
                <Send className="icone-sm" aria-hidden />
                {e.destino}
              </span>
              <pre className="busca-acao-codigo" tabIndex={0}>
                {e.conteudo}
              </pre>
            </div>
          ))}
        </div>
      </Recolhivel>
    </section>
  );
}

/** Texto da resposta em Markdown, com as citações [n] como chips que levam até a fonte. */
function TextoResposta({ resposta, aoCitar }: { resposta: RespostaBusca; aoCitar: (n: number) => void }) {
  const porNumero = useMemo(() => new Map(resposta.fontes.map((f) => [f.n, f])), [resposta.fontes]);
  const texto = useMemo(() => marcarCitacoes(resposta.texto, new Set(porNumero.keys())), [resposta.texto, porNumero]);

  const componentes = useMemo<Components>(
    () => ({
      h1: ({ children }) => <h3 className="busca-md-h">{children}</h3>,
      h2: ({ children }) => <h3 className="busca-md-h">{children}</h3>,
      h3: ({ children }) => <h4 className="busca-md-h">{children}</h4>,
      table: ({ children }) => (
        <div className="busca-md-tabela" tabIndex={0} role="region" aria-label="Tabela">
          <table>{children}</table>
        </div>
      ),
      a: ({ href, children }) => {
        const n = numeroDoLinkFonte(href);
        const fonte = n === null ? undefined : porNumero.get(n);
        if (fonte !== undefined) {
          return (
            <button
              type="button"
              className="busca-citacao"
              onClick={() => aoCitar(fonte.n)}
              aria-label={`Fonte ${fonte.n}: ${fonte.titulo}`}
              title={fonte.titulo}
            >
              {fonte.n}
            </button>
          );
        }
        // Links escritos pela IA não abrem nada sozinhos: viram texto com o endereço à vista.
        return (
          <span className="busca-link-texto" title={href}>
            {children}
          </span>
        );
      },
    }),
    [porNumero, aoCitar],
  );

  return (
    <div className="busca-markdown">
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={componentes}>
        {texto}
      </ReactMarkdown>
    </div>
  );
}

function ErroDoTurno({ turno, aoTentarDeNovo, bloqueado }: { turno: Turno; aoTentarDeNovo: (t: Turno) => void; bloqueado: boolean }) {
  if (turno.parada) {
    return (
      <div className="busca-erro busca-parada" role="status">
        <p className="busca-erro-titulo">
          <Square className="icone-sm" aria-hidden />
          Busca parada antes de terminar.
        </p>
        <p className="legenda">O que a IA já tinha feito está nas etapas acima.</p>
        <button type="button" className="botao busca-botao-acao" disabled={bloqueado} onClick={() => aoTentarDeNovo(turno)}>
          <RotateCcw className="icone-sm" aria-hidden />
          Tentar de novo
        </button>
      </div>
    );
  }
  return (
    <div className="busca-erro" role="alert">
      <p className="busca-erro-titulo erro">
        <CircleAlert className="icone-sm" aria-hidden />
        {turno.erro}
      </p>
      <p className="legenda">{dicaDeErro(turno.erro ?? "")}</p>
      <button type="button" className="botao busca-botao-acao" disabled={bloqueado} onClick={() => aoTentarDeNovo(turno)}>
        <RotateCcw className="icone-sm" aria-hidden />
        Tentar de novo
      </button>
    </div>
  );
}

function TurnoBusca({
  turno,
  ehUltimo,
  bloqueado,
  aoAbrirFonte,
  aoTentarDeNovo,
}: {
  turno: Turno;
  ehUltimo: boolean;
  bloqueado: boolean;
  aoAbrirFonte: (f: Fonte) => void;
  aoTentarDeNovo: (turno: Turno) => void;
}) {
  const [pedido, setPedido] = useState<PedidoFonte | null>(null);
  const t = turno;
  const r = t.resposta;
  const semFontes = r !== null && r.fontes.length === 0 && r.acoes.length === 0;
  const aoCitar = useCallback((n: number) => setPedido((p) => ({ n, tick: (p?.tick ?? 0) + 1 })), []);

  return (
    <li className="busca-turno">
      <div className="busca-pergunta">
        <p className="busca-bolha" title={hora(t.momento)}>
          {t.pergunta}
        </p>
      </div>
      <div className="busca-ia">
        <SeloMotor motor={t.motor} />
        <div className="busca-ia-conteudo">
          <div className="busca-ia-cabecalho">
            <span className="busca-ia-nome">{infoMotor(t.motor).rotulo}</span>
            {!t.carregando && <span className="busca-ia-hora">{hora(t.momento)}</span>}
          </div>

          <GrupoPassos passos={t.passos} etapas={t.etapas} emAndamento={t.carregando} />
          {t.carregando && <Pensando etapas={t.etapas} />}

          {/* A resposta é anunciada quando chega; o contêiner existe desde o começo para o leitor de tela ouvir a troca. */}
          <div className="busca-resposta" aria-live="polite">
            {r !== null && <TextoResposta resposta={r} aoCitar={aoCitar} />}
          </div>

          {(t.erro !== null || t.parada) && <ErroDoTurno turno={t} aoTentarDeNovo={aoTentarDeNovo} bloqueado={bloqueado} />}

          {r !== null && (
            <>
              {r.avisos.length > 0 && (
                <ul className="busca-avisos">
                  {r.avisos.map((a) => (
                    <li key={a} className="busca-alerta">
                      <Info className="icone-sm" aria-hidden />
                      <span>{a}</span>
                    </li>
                  ))}
                </ul>
              )}
              <FontesResposta fontes={r.fontes} pedido={pedido} aoAbrir={aoAbrirFonte} />
              {semFontes && (
                <p className="legenda busca-sem-fontes">
                  <Info className="icone-sm" aria-hidden />
                  Nenhuma fonte foi usada nesta resposta. Tente outras palavras ou um escopo maior.
                </p>
              )}
              <EnviadosParaFora resposta={r} />
              {r.log != null && r.log.erro_gravacao !== null && <AvisoLogBusca log={r.log} />}
              {r.acoes.length > 0 && (
                <section className="busca-acoes" aria-label="Ações propostas">
                  {r.acoes.map((a) => (
                    <CartaoAcao key={a.id} acao={a} />
                  ))}
                </section>
              )}
              <div className="busca-resposta-acoes">
                <BotaoCopiar texto={r.texto} rotulo="a resposta" />
                {ehUltimo && (
                  <button type="button" className="botao botao-compacto" disabled={bloqueado} onClick={() => aoTentarDeNovo(t)}>
                    <RotateCcw className="icone-sm" aria-hidden />
                    Tentar de novo
                  </button>
                )}
              </div>
            </>
          )}
        </div>
      </div>
    </li>
  );
}

/** Conversa: a pergunta como bolha à direita e a resposta da IA como texto corrido, sem caixa. */
export function MensagensBusca({
  turnos,
  bloqueado,
  aoAbrirFonte,
  aoTentarDeNovo,
}: {
  turnos: Turno[];
  /** Há uma busca rodando: os botões que começam outra ficam desabilitados. */
  bloqueado: boolean;
  aoAbrirFonte: (f: Fonte) => void;
  aoTentarDeNovo: (turno: Turno) => void;
}) {
  return (
    <ol className="busca-lista" aria-label="Conversa">
      {turnos.map((t, i) => (
        <TurnoBusca
          key={t.id}
          turno={t}
          ehUltimo={i === turnos.length - 1}
          bloqueado={bloqueado}
          aoAbrirFonte={aoAbrirFonte}
          aoTentarDeNovo={aoTentarDeNovo}
        />
      ))}
    </ol>
  );
}
