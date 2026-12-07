import { useState } from "react";
import { Check, CircleAlert, CircleDashed, ExternalLink, FilePen, FilePlus, LoaderCircle, SquareTerminal, Trash2, TriangleAlert, X } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { mensagemDeErro } from "../../api";
import { BotaoCopiar } from "../../componentes/BotaoCopiar";
import { buscaAcaoAprovar, buscaAcaoRecusar, type AcaoProposta, type ResultadoAcao, type TipoAcao } from "./apiBusca";
import {
  contarMudancas,
  diffLinhas,
  recortarDiff,
  rotuloCopiaAcao,
  textoParaCopiarAcao,
  type LinhaDiff,
  type TrechoDiff,
} from "./diffBusca";
import { rotuloTipoAcao } from "./estadoBusca";

const ICONES: Record<TipoAcao, LucideIcon> = {
  criar_arquivo: FilePlus,
  editar_arquivo: FilePen,
  apagar: Trash2,
  executar_comando: SquareTerminal,
  abrir_programa: ExternalLink,
};

type Situacao = "pendente" | "executando" | "feito" | "falhou" | "recusado";

const SINAIS: Record<LinhaDiff["tipo"], string> = { igual: " ", adicionada: "+", removida: "-" };
const ROTULO_SINAL: Record<LinhaDiff["tipo"], string> = { igual: "", adicionada: "Adicionada: ", removida: "Removida: " };

/** Texto exato do que muda, linha a linha, com o sinal + ou - além da cor. */
function BlocoDiff({ rotulo, trechos }: { rotulo: string; trechos: readonly TrechoDiff[] }) {
  return (
    <div className="busca-diff" role="region" aria-label={rotulo} tabIndex={0}>
      {trechos.map((t, i) =>
        t.separador === true ? (
          <div key={`s${i}`} className="busca-diff-separador">
            {t.ocultas === 1 ? "1 linha igual" : `${t.ocultas} linhas iguais`}
          </div>
        ) : (
          <div key={`l${i}`} className={`busca-diff-linha is-${t.tipo}`}>
            <span className="busca-diff-sinal" aria-hidden>
              {SINAIS[t.tipo]}
            </span>
            {ROTULO_SINAL[t.tipo] !== "" && <span className="so-leitor">{ROTULO_SINAL[t.tipo]}</span>}
            <span className="busca-diff-texto">{t.texto === "" ? " " : t.texto}</span>
          </div>
        ),
      )}
    </div>
  );
}

/** Linha de dado exato (arquivo, pasta, comando): mono, em uma linha com o texto completo no tooltip. */
function Dado({ rotulo, texto, quebrar }: { rotulo: string; texto: string; quebrar?: boolean }) {
  return (
    <div className="busca-acao-dado">
      <dt>{rotulo}</dt>
      <dd className={quebrar ? "is-quebra" : undefined} title={texto}>
        {texto}
      </dd>
    </div>
  );
}

function trechosDoConteudo(conteudo: string): LinhaDiff[] {
  return diffLinhas("", conteudo);
}

const BADGES: Record<Situacao, { texto: string; Icone: LucideIcon }> = {
  pendente: { texto: "Aguardando sua aprovação", Icone: CircleDashed },
  executando: { texto: "Executando", Icone: LoaderCircle },
  feito: { texto: "Feito", Icone: Check },
  falhou: { texto: "Não executada", Icone: CircleAlert },
  recusado: { texto: "Recusada", Icone: X },
};

/**
 * Cartão de uma ação proposta pela IA (AIE-61). Mostra exatamente o que vai acontecer (caminho,
 * comando ou o que muda no conteúdo) e só executa com o clique em "Aprovar e executar" nesta ação;
 * não existe aprovar tudo, e só o id vai para o backend.
 */
export function CartaoAcao({ acao }: { acao: AcaoProposta }) {
  const [situacao, setSituacao] = useState<Situacao>("pendente");
  const [resultado, setResultado] = useState<ResultadoAcao | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [verTudo, setVerTudo] = useState(false);
  const Icone = ICONES[acao.tipo] ?? CircleAlert;
  const perigosa = acao.tipo === "apagar" || acao.tipo === "executar_comando" || acao.tipo === "abrir_programa";
  const badge = BADGES[situacao];

  async function aprovar() {
    setSituacao("executando");
    setErro(null);
    try {
      const r = await buscaAcaoAprovar(acao.id);
      setResultado(r);
      setSituacao(r.ok ? "feito" : "falhou");
    } catch (e: unknown) {
      setErro(mensagemDeErro(e));
      setSituacao("falhou");
    }
  }

  async function recusar() {
    setSituacao("recusado");
    try {
      await buscaAcaoRecusar(acao.id);
    } catch {
      // A ação já não existe no app: recusada de qualquer forma.
    }
  }

  const resolvida = situacao !== "pendente" && situacao !== "executando";

  // O que muda no conteúdo: edição mostra o diff; criação, o texto todo como linhas novas.
  let diff: LinhaDiff[] | null = null;
  if (acao.tipo === "editar_arquivo" && acao.conteudo !== null) {
    diff = diffLinhas(acao.conteudo_atual ?? "", acao.conteudo);
  } else if (acao.tipo === "criar_arquivo" && acao.conteudo !== null) {
    diff = trechosDoConteudo(acao.conteudo);
  }
  const mudancas = diff === null ? null : contarMudancas(diff);
  const podeRecortar = acao.tipo === "editar_arquivo" && diff !== null && diff.some((l) => l.tipo === "igual");
  const textoCopiar = textoParaCopiarAcao(acao);

  return (
    <article
      className={`busca-acao busca-acao-${situacao}${perigosa ? " busca-acao-perigosa" : ""}`}
      aria-label={`Ação proposta${perigosa ? " (atenção)" : ""}: ${acao.titulo}`}
    >
      <header className="busca-acao-cabecalho">
        <Icone className="icone-md busca-acao-icone" strokeWidth={1.75} aria-hidden />
        <div className="busca-acao-titulos">
          <span className="busca-acao-titulo">{acao.titulo}</span>
          <span className="busca-acao-tipo">{rotuloTipoAcao(acao.tipo)}</span>
        </div>
        <div className="busca-acao-cabecalho-acoes">
          {textoCopiar !== null && <BotaoCopiar texto={textoCopiar} rotulo={rotuloCopiaAcao(acao.tipo)} />}
          <span className={`busca-acao-situacao is-${situacao}`}>
            <badge.Icone
              className={situacao === "executando" ? "icone-sm busca-girando" : "icone-sm"}
              strokeWidth={1.75}
              aria-hidden
            />
            {badge.texto}
          </span>
        </div>
      </header>

      {acao.alerta && (
        <p className="busca-alerta" role="note">
          <TriangleAlert className="icone-sm" aria-hidden />
          <span>{acao.alerta}</span>
        </p>
      )}

      <dl className="busca-acao-dados">
        {acao.caminho && (
          <Dado
            rotulo={acao.tipo === "apagar" ? "Vai para a lixeira" : acao.tipo === "abrir_programa" ? "Programa ou arquivo" : "Arquivo"}
            texto={acao.caminho}
            quebrar
          />
        )}
        {acao.pasta && <Dado rotulo="Pasta onde roda" texto={acao.pasta} quebrar />}
        {acao.comando && <Dado rotulo="Comando exato" texto={acao.comando} quebrar />}
      </dl>

      {diff !== null && (
        <div className="busca-acao-muda">
          <div className="busca-acao-muda-topo">
            <span className="busca-acao-rotulo">
              {acao.tipo === "editar_arquivo" ? "O que muda" : "Conteúdo do arquivo novo"}
            </span>
            {mudancas !== null && (
              <span className="busca-acao-contagem">
                <span className="is-mais">+{mudancas.adicionadas}</span>
                {mudancas.removidas > 0 && <span className="is-menos">-{mudancas.removidas}</span>}
              </span>
            )}
            {podeRecortar && (
              <button type="button" className="busca-link-botao" aria-pressed={verTudo} onClick={() => setVerTudo((v) => !v)}>
                {verTudo ? "Mostrar só o que muda" : "Mostrar o arquivo inteiro"}
              </button>
            )}
          </div>
          <BlocoDiff
            rotulo={acao.tipo === "editar_arquivo" ? "O que muda no arquivo" : "Conteúdo do arquivo novo"}
            trechos={acao.tipo === "editar_arquivo" && !verTudo ? recortarDiff(diff) : diff}
          />
        </div>
      )}

      {!resolvida && (
        <div className="busca-acao-rodape">
          <p className="legenda busca-acao-garantia">
            {situacao === "executando"
              ? "Executando a ação..."
              : acao.tipo === "abrir_programa"
                ? "Nada foi aberto antes da sua aprovação."
                : "Nada foi gravado antes da sua aprovação."}
          </p>
          <div className="busca-acao-botoes">
            <button type="button" className="botao busca-botao-acao" disabled={situacao === "executando"} onClick={() => void recusar()}>
              <X className="icone-sm" aria-hidden />
              Recusar
            </button>
            <button
              type="button"
              className="botao botao-primario busca-botao-acao"
              disabled={situacao === "executando"}
              aria-busy={situacao === "executando"}
              onClick={() => void aprovar()}
            >
              {situacao === "executando" ? (
                <LoaderCircle className="icone-sm busca-girando" aria-hidden />
              ) : (
                <Check className="icone-sm" aria-hidden />
              )}
              {situacao === "executando" ? "Executando..." : "Aprovar e executar"}
            </button>
          </div>
        </div>
      )}

      <div role="status" aria-live="polite" className="busca-acao-retorno">
        {situacao === "recusado" && <p className="legenda">Ação recusada. Nada foi feito.</p>}
        {situacao === "feito" && resultado && (
          <p className="texto-sucesso busca-acao-mensagem">
            <Check className="icone-sm" aria-hidden />
            {resultado.mensagem}
          </p>
        )}
        {situacao === "falhou" && (
          <>
            <p className="erro busca-acao-mensagem">
              <CircleAlert className="icone-sm" aria-hidden />
              {erro ?? resultado?.mensagem ?? "A ação não foi executada."}
            </p>
            <p className="legenda">Esta proposta já foi usada. Peça a ação de novo à IA se ainda quiser fazê-la.</p>
          </>
        )}
        {resultado?.saida && (
          <div className="busca-acao-saida">
            <span className="busca-acao-rotulo">Saída</span>
            <pre className="busca-acao-codigo" tabIndex={0}>
              {resultado.saida}
            </pre>
          </div>
        )}
      </div>
    </article>
  );
}
