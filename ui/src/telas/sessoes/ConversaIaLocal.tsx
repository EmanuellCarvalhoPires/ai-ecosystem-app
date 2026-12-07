import { useMemo, useState, type ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { Brain, ChevronRight, CircleSlash, ExternalLink, FileText, Globe, RotateCcw, TriangleAlert, Wrench } from "lucide-react";
import { mensagemDeErro } from "../../api";
import { AgentBadge } from "../../componentes/AgentBadge";
import { formatarMomento } from "../../formatos";
import { avisar } from "../comum/avisos";
import { buscaAbrirArquivo, iaLocalLogRegravar } from "../busca/apiBusca";
import { consultaDaChamada, textoSemExecucao } from "../busca/passosBusca";
import {
  deduplicarArquivosTurno,
  ehCaminhoAbsoluto,
  ehLimiteIlimitado,
  ehNotaDoCofre,
  formatarDuracao,
  formatarTamanho,
  formatarTokens,
  montarTurnos,
  rotuloAcaoArquivo,
  textoLimite,
  type DetalheIaLocal,
  type LinhaFerramenta,
  type TurnoIaLocal,
} from "./iaLocal";
import "./iaLocal.css";

const COMPONENTES_MARKDOWN: Components = {
  h1: ({ children }) => <h3 className="log-md-h">{children}</h3>,
  h2: ({ children }) => <h3 className="log-md-h">{children}</h3>,
  h3: ({ children }) => <h4 className="log-md-h">{children}</h4>,
  table: ({ children }) => (
    <div className="log-md-tabela-wrap">
      <table>{children}</table>
    </div>
  ),
  a: ({ href, children }) => (
    <a href={href} target="_blank" rel="noreferrer">
      {children}
    </a>
  ),
};

/** Seção recolhível da resposta (Raciocínio, Ferramentas usadas, Arquivos gerados). */
function Secao({
  icone,
  titulo,
  selo,
  resumo,
  abertaInicial = false,
  children,
}: {
  icone: ReactNode;
  titulo: string;
  /** Texto de destaque ao lado do título ("Oculto na resposta"). */
  selo?: string;
  /** Texto à direita do cabeçalho. */
  resumo?: string;
  abertaInicial?: boolean;
  children: ReactNode;
}) {
  return (
    <details className="ia-secao" open={abertaInicial}>
      <summary className="ia-secao-resumo">
        <ChevronRight className="ia-secao-seta" size={14} strokeWidth={1.75} aria-hidden />
        {icone}
        <span className="ia-secao-titulo">{titulo}</span>
        {selo !== undefined && <span className="ia-secao-selo">{selo}</span>}
        {resumo !== undefined && <span className="ia-secao-direita">{resumo}</span>}
      </summary>
      <div className="ia-secao-corpo">{children}</div>
    </details>
  );
}

function SecaoRaciocinio({ turno }: { turno: TurnoIaLocal }) {
  const r = turno.raciocinio;
  const icone = r.estado === "desligado" || r.estado === "sem_exposicao" ? <CircleSlash size={14} strokeWidth={1.75} aria-hidden /> : <Brain size={14} strokeWidth={1.75} aria-hidden />;

  if (r.estado === "desligado") {
    return (
      <Secao icone={icone} titulo="Raciocínio" selo="Desligado">
        <p className="legenda">O raciocínio estava desligado quando esta pergunta foi feita, então não há texto para mostrar. Mude em Configurações, Busca com IA.</p>
      </Secao>
    );
  }
  if (r.estado === "sem_exposicao") {
    const justificativas = turno.chamadas.map((c) => c.justificativa).filter((j): j is string => j !== null && j.trim() !== "");
    return (
      <Secao icone={icone} titulo="Raciocínio" selo="Este modelo não expõe raciocínio">
        <p className="legenda">
          O modelo decide sem mostrar o pensamento, então não há texto de raciocínio para guardar. O log mantém só as justificativas curtas que o agente escreveu a cada passo.
        </p>
        {justificativas.length > 0 && (
          <>
            <p className="ia-rotulo">Justificativas do agente</p>
            <ul className="ia-justificativas">
              {justificativas.map((j, i) => (
                <li key={i}>{j}</li>
              ))}
            </ul>
          </>
        )}
      </Secao>
    );
  }
  const total = turno.chamadas.length;
  const resumoRaciocinio = ehLimiteIlimitado(r.limite)
    ? `${formatarTokens(r.usados)} tokens · ${formatarDuracao(r.duracaoMs)}`
    : `${formatarTokens(r.usados)} de ${formatarTokens(r.limite)} tokens · ${formatarDuracao(r.duracaoMs)}`;
  return (
    <Secao
      icone={icone}
      titulo="Raciocínio"
      selo="Oculto na resposta"
      resumo={resumoRaciocinio}
    >
      {r.estado === "cota_esgotada" && (
        <p className="ia-aviso">
          <TriangleAlert size={14} strokeWidth={1.75} aria-hidden />
          <span>
            Cota esgotada: {formatarTokens(r.usados)} de {formatarTokens(r.limite)} tokens usados. O limite acabou na chamada {r.chamadaEsgotou} de {total}: a IA seguiu sem raciocinar e respondeu com a parte reservada ao resumo final. Para perguntas longas, aumente o limite em Configurações.
          </span>
        </p>
      )}
      {turno.chamadas.map((c) => (
        <div key={c.indice} className="ia-chamada">
          <p className="ia-rotulo">
            Chamada {c.indice} de {total}
            <span className="legenda"> ({formatarTokens(c.tokens_raciocinio)} tokens{c.cota_esgotada ? ", limite atingido" : ""})</span>
          </p>
          {c.raciocinio !== null && c.raciocinio.trim() !== "" ? (
            <p className="ia-texto-raciocinio">{c.raciocinio}</p>
          ) : (
            <p className="legenda">
              {c.justificativa !== null ? `Justificativa do agente: ${c.justificativa}` : "Sem raciocínio nesta chamada."}
            </p>
          )}
        </div>
      ))}
    </Secao>
  );
}

function ItemFerramenta({ f }: { f: LinhaFerramenta }) {
  const consulta = consultaDaChamada({
    tool: f.tool,
    argumentos: f.consulta,
    consultaIa: f.consulta_ia,
    consultaApp: f.consulta_app,
  });
  return (
    <details className={f.erro ? "ia-ferramenta ia-ferramenta-erro" : "ia-ferramenta"}>
      <summary className="ia-ferramenta-resumo">
        <ChevronRight className="ia-secao-seta" size={13} strokeWidth={1.75} aria-hidden />
        <span className="ia-ferramenta-nome mono">{f.tool}</span>
        <span className="ia-ferramenta-descricao">{f.resumo}</span>
        {f.externo && (
          <span className="ia-ferramenta-externo" title="Saiu do computador (internet ou Atlassian)">
            <Globe size={12} strokeWidth={1.75} aria-hidden />
            externo
          </span>
        )}
        {f.erro && <span className="ia-ferramenta-falha">erro</span>}
        <span className="ia-ferramenta-tempo">{formatarDuracao(f.duracao_ms)}</span>
      </summary>
      <div className="ia-ferramenta-corpo">
        <p className="ia-rotulo">Consulta</p>
        <p className="legenda">O que a IA emitiu</p>
        <pre className="ia-codigo" tabIndex={0}>
          {consulta.ia}
        </pre>
        <p className="legenda">O que o app executou</p>
        <pre className="ia-codigo" tabIndex={0}>
          {consulta.app ?? textoSemExecucao(false)}
        </pre>
        <p className="ia-rotulo">Argumentos</p>
        <pre className="ia-codigo" tabIndex={0}>
          {f.consulta}
        </pre>
        <p className="ia-rotulo">
          Resposta <span className="legenda">({formatarTamanho(new Blob([f.resposta]).size)})</span>
        </p>
        <pre className="ia-codigo" tabIndex={0}>
          {f.resposta}
        </pre>
        {f.mascarados > 0 && (
          <p className="ia-aviso ia-aviso-leve">
            {f.mascarados === 1 ? "1 valor protegido foi mascarado" : `${f.mascarados} valores protegidos foram mascarados`} antes de gravar o log.
          </p>
        )}
      </div>
    </details>
  );
}

function SecaoFerramentas({ turno }: { turno: TurnoIaLocal }) {
  const n = turno.ferramentas.length;
  if (n === 0) return null;
  return (
    <Secao
      icone={<Wrench size={14} strokeWidth={1.75} aria-hidden />}
      titulo="Ferramentas usadas"
      resumo={`${n} ${n === 1 ? "chamada" : "chamadas"} · consultas e respostas completas`}
    >
      <div className="ia-ferramentas">
        {turno.ferramentas.map((f) => (
          <ItemFerramenta key={f.id} f={f} />
        ))}
      </div>
    </Secao>
  );
}

function SecaoArquivos({ turno, aoAbrirNota }: { turno: TurnoIaLocal; aoAbrirNota: (caminho: string) => void }) {
  // O mesmo caminho pode aparecer como "proposto" e depois "criado": vale o último.
  const arquivos = useMemo(() => deduplicarArquivosTurno(turno.arquivos), [turno.arquivos]);
  if (arquivos.length === 0) return null;

  async function abrirExterno(caminho: string) {
    try {
      await buscaAbrirArquivo(caminho);
    } catch (e: unknown) {
      avisar(mensagemDeErro(e), { tipo: "erro" });
    }
  }

  return (
    <Secao
      icone={<FileText size={14} strokeWidth={1.75} aria-hidden />}
      titulo="Arquivos gerados"
      resumo={`${arquivos.length} ${arquivos.length === 1 ? "arquivo" : "arquivos"}`}
      abertaInicial
    >
      <ul className="ia-arquivos">
        {arquivos.map((a) => (
          <li key={a.caminho} className="ia-arquivo">
            <span className="mono ia-arquivo-caminho">{a.caminho}</span>
            <span className="legenda">
              {rotuloAcaoArquivo(a.acao, a.caminho)}
              {a.tamanho !== null ? ` · ${formatarTamanho(a.tamanho)}` : ""} · {formatarMomento(a.momento)}
            </span>
            {a.acao !== "proposto" && ehNotaDoCofre(a.caminho) && (
              <button type="button" className="botao botao-compacto" onClick={() => aoAbrirNota(a.caminho)}>
                <FileText className="icone-sm" strokeWidth={1.75} aria-hidden /> Abrir nota
              </button>
            )}
            {a.acao !== "proposto" && !ehNotaDoCofre(a.caminho) && ehCaminhoAbsoluto(a.caminho) && (
              <button type="button" className="botao botao-compacto" onClick={() => void abrirExterno(a.caminho)}>
                <ExternalLink className="icone-sm" strokeWidth={1.75} aria-hidden /> Abrir arquivo
              </button>
            )}
          </li>
        ))}
      </ul>
    </Secao>
  );
}

function TurnoConversa({
  turno,
  detalhe,
  aoAbrirNota,
}: {
  turno: TurnoIaLocal;
  detalhe: DetalheIaLocal;
  aoAbrirNota: (caminho: string) => void;
}) {
  const { meta } = detalhe;
  const aoVivo = meta.estado === "ao_vivo" && turno.resposta === null && turno.erro === null;
  return (
    <>
      {turno.pergunta !== null && (
        <li className="log-chat-item log-chat-usuario">
          <div className="log-meta-usuario">
            <strong className="log-usuario-nome">Você</strong>
            <span className="log-usuario-hora">{formatarMomento(turno.pergunta.momento)}</span>
          </div>
          <div className="log-bolha-usuario">{turno.pergunta.texto}</div>
        </li>
      )}
      <li className="log-chat-item log-chat-ia">
        <div className="log-ia-cabecalho">
          <AgentBadge agente="ia-local" tamanho={24} decorativo />
          <strong className="log-ia-nome">IA local</strong>
          <span className="legenda">
            {meta.modelo_nome} · raciocínio {turno.pergunta ? textoLimite(turno.pergunta.raciocinio_limite).toLowerCase() : "desligado"}
          </span>
          {turno.resposta !== null && <span className="log-ia-hora">{formatarMomento(turno.resposta.momento)}</span>}
        </div>
        <div className="ia-corpo">
          <SecaoRaciocinio turno={turno} />
          <SecaoFerramentas turno={turno} />
          <SecaoArquivos turno={turno} aoAbrirNota={aoAbrirNota} />
          {aoVivo && <p className="legenda ia-gravando">Gravando o log a cada passo...</p>}
          {turno.resposta !== null && (
            <div className="log-markdown ia-resposta">
              {turno.resposta.cancelada && <p className="legenda">Busca interrompida antes de terminar.</p>}
              <ReactMarkdown remarkPlugins={[remarkGfm]} components={COMPONENTES_MARKDOWN}>
                {turno.resposta.texto}
              </ReactMarkdown>
            </div>
          )}
          {turno.erro !== null && (
            <p className="ia-aviso ia-aviso-erro" role="alert">
              <TriangleAlert size={14} strokeWidth={1.75} aria-hidden />
              <span>{turno.erro.mensagem}</span>
            </p>
          )}
        </div>
      </li>
    </>
  );
}

/**
 * Visão Conversa de um log da IA local: as perguntas e, em cada resposta, as seções Raciocínio
 * (oculto na resposta), Ferramentas usadas (consulta e resposta completas) e Arquivos gerados.
 */
export function ConversaIaLocal({
  detalhe,
  aoAbrirNota,
  aoRecarregar,
}: {
  detalhe: DetalheIaLocal;
  aoAbrirNota: (caminho: string) => void;
  /** Relê o log (depois do "Tentar de novo"). */
  aoRecarregar: () => void;
}) {
  const turnos = useMemo(() => montarTurnos(detalhe.linhas), [detalhe.linhas]);
  const [regravando, setRegravando] = useState(false);
  const erro = detalhe.meta.erro_gravacao;

  async function tentarDeNovo() {
    setRegravando(true);
    try {
      const info = await iaLocalLogRegravar(detalhe.meta.id);
      if (info.erro_gravacao === null) avisar("Log gravado.", { tipo: "sucesso" });
      else avisar(info.erro_gravacao, { tipo: "erro" });
    } catch (e: unknown) {
      avisar(mensagemDeErro(e), { tipo: "erro" });
    } finally {
      setRegravando(false);
      aoRecarregar();
    }
  }

  if (turnos.length === 0) return <p className="legenda">Nenhuma pergunta registrada neste log.</p>;
  return (
    <>
      <ol className="log-chat-lista">
        {turnos.map((t) => (
          <TurnoConversa key={t.turno} turno={t} detalhe={detalhe} aoAbrirNota={aoAbrirNota} />
        ))}
      </ol>
      {erro !== null && (
        <div className="ia-aviso ia-aviso-erro ia-erro-log" role="alert">
          <TriangleAlert size={14} strokeWidth={1.75} aria-hidden />
          <p>
            {erro} A resposta apareceu normalmente, mas esta pergunta ficou sem registro. Libere espaço e tente de novo.
          </p>
          <button type="button" className="botao" disabled={regravando} onClick={() => void tentarDeNovo()}>
            <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden /> Tentar de novo
          </button>
        </div>
      )}
    </>
  );
}
