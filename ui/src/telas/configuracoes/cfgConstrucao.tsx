import { useCallback, useEffect, useRef, useState } from "react";
import { Download, FolderOpen, Hammer, Square } from "lucide-react";
import { mensagemDeErro } from "../../api";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { formatarMomento } from "../../formatos";
import {
  aoChegarLinhas,
  aoMudarConstrucao,
  aplicarLote,
  construcaoCancelar,
  construcaoDefinirRepositorio,
  construcaoEstado,
  construcaoIniciar,
  escolherRepositorio,
  instaladorPronto,
  motivoDesativado,
  rotuloSituacao,
  type EstadoConstrucao,
  type SaidaTela,
} from "./construcao";

interface Props {
  /** O build mudou de estado (começou ou terminou): a seção lê o resto de novo. */
  aoMudar: () => void;
  /** "Atualizar agora" com o instalador recém-gerado: a seção segue o fluxo de atualização. */
  aoAtualizar: (instalador: string) => void;
  /** A atualização está em andamento: nada aqui pode ser clicado. */
  bloqueado: boolean;
}

/** Distância do fim, em px, até a qual a saída continua acompanhando as linhas novas. */
const MARGEM_ROLAGEM = 24;

export function CartaoConstrucao({ aoMudar, aoAtualizar, bloqueado }: Props) {
  const [estado, setEstado] = useState<EstadoConstrucao | null>(null);
  const [saida, setSaida] = useState<SaidaTela>({ linhas: [], total: 0 });
  const [ocupado, setOcupado] = useState(false);
  const retorno = useRetorno();
  const { mostrarErro, limpar } = retorno;
  const saidaRef = useRef<HTMLPreElement | null>(null);
  const colada = useRef(true);
  const aoMudarRef = useRef(aoMudar);
  useEffect(() => {
    aoMudarRef.current = aoMudar;
  }, [aoMudar]);

  const carregar = useCallback(async () => {
    try {
      const novo = await construcaoEstado();
      setEstado(novo);
      // Só avança: linhas que chegaram por evento enquanto a leitura voltava não se perdem.
      setSaida((atual) => (novo.linhas_total >= atual.total ? { linhas: novo.linhas, total: novo.linhas_total } : atual));
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    }
  }, [mostrarErro]);

  useEffect(() => {
    let ativo = true;
    const soltar: Array<() => void> = [];
    void (async () => {
      const linhas = await aoChegarLinhas((lote) => setSaida((atual) => aplicarLote(atual, lote)));
      const mudou = await aoMudarConstrucao(() => {
        void carregar().then(() => aoMudarRef.current());
      });
      if (ativo) soltar.push(linhas, mudou);
      else {
        linhas();
        mudou();
      }
      if (ativo) await carregar();
    })();
    return () => {
      ativo = false;
      soltar.forEach((s) => s());
    };
  }, [carregar]);

  const rodando = estado?.rodando ?? false;
  const totalLinhas = saida.linhas.length;

  useEffect(() => {
    const el = saidaRef.current;
    if (el && colada.current) el.scrollTop = el.scrollHeight;
  }, [totalLinhas, rodando]);

  function aoRolar() {
    const el = saidaRef.current;
    if (el) colada.current = el.scrollHeight - el.scrollTop - el.clientHeight <= MARGEM_ROLAGEM;
  }

  async function definir(caminho: string | null) {
    limpar();
    setOcupado(true);
    try {
      setEstado(await construcaoDefinirRepositorio(caminho));
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  async function escolher() {
    try {
      const caminho = await escolherRepositorio();
      if (caminho !== null) await definir(caminho);
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    }
  }

  async function gerar() {
    limpar();
    setOcupado(true);
    colada.current = true;
    setSaida({ linhas: [], total: 0 });
    try {
      setEstado(await construcaoIniciar());
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
      await carregar();
    } finally {
      setOcupado(false);
    }
  }

  async function cancelar() {
    limpar();
    try {
      setEstado(await construcaoCancelar());
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
      await carregar();
    }
  }

  if (estado === null) {
    return (
      <div className="cartao cartao-agente" id="cfg-construcao">
        <h3>Gerar instalador</h3>
        <p className="legenda">Carregando...</p>
        <Retorno retorno={retorno} />
      </div>
    );
  }

  const desativado = motivoDesativado(estado);
  const registro = estado.registro;
  const pronto = instaladorPronto(estado);
  const falhou = registro !== null && !rodando && registro.situacao !== "concluido" && registro.situacao !== "rodando";

  return (
    <div className="cartao cartao-agente" id="cfg-construcao">
      <h3>Gerar instalador</h3>
      <p className="legenda">
        Recompila o app e gera o <span className="mono">...-setup.exe</span> sem sair daqui. Roda{" "}
        <span className="mono">{estado.comando}</span> na pasta do repositório, só quando você clica. Serve a quem
        desenvolve o app; o app nunca fecha nem se atualiza sozinho.
      </p>

      <p className="legenda">Repositório do app</p>
      {estado.repositorio !== null ? (
        <p className="mono">{estado.repositorio}</p>
      ) : (
        <p className="legenda">Nenhuma pasta escolhida.</p>
      )}
      <div className="linha-botoes">
        <button type="button" className="botao" onClick={() => void escolher()} disabled={rodando || ocupado || bloqueado}>
          <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
          Escolher pasta
        </button>
        {estado.repositorio === null && estado.sugestao !== null && (
          <button
            type="button"
            className="botao"
            title={estado.sugestao}
            onClick={() => void definir(estado.sugestao)}
            disabled={rodando || ocupado || bloqueado}
          >
            Usar a pasta encontrada
          </button>
        )}
      </div>

      <div className="linha-botoes">
        <button
          type="button"
          className="botao botao-primario"
          onClick={() => void gerar()}
          disabled={desativado !== null || ocupado || bloqueado}
          aria-describedby={desativado !== null ? "construcao-motivo" : undefined}
        >
          <Hammer className="icone-sm" strokeWidth={1.75} aria-hidden />
          {rodando ? "Gerando..." : "Gerar instalador"}
        </button>
        {rodando && (
          <button type="button" className="botao" onClick={() => void cancelar()}>
            <Square className="icone-sm" strokeWidth={1.75} aria-hidden />
            Cancelar
          </button>
        )}
      </div>
      {desativado !== null && !rodando && (
        <p id="construcao-motivo" className="legenda">
          {desativado}
        </p>
      )}

      {registro !== null && (
        <div className="construcao-resultado" role="status" aria-live="polite">
          <p className={pronto ? "texto-sucesso" : falhou ? "erro" : "legenda"}>
            <strong>{rotuloSituacao(rodando ? "rodando" : registro.situacao)}</strong>
            <span className="legenda"> · iniciado em {formatarMomento(registro.iniciado_em)}</span>
          </p>
          {falhou && registro.mensagem !== null && (
            <p className="erro" role="alert">
              {registro.mensagem}
            </p>
          )}
          {pronto && (
            <>
              <p className="mono">{pronto.instalador}</p>
              <p className="legenda">
                Versão {pronto.versao ?? "desconhecida"}
                {pronto.terminado_em && <> · pronto em {formatarMomento(pronto.terminado_em)}</>}
              </p>
              <div className="linha-botoes">
                <button
                  type="button"
                  className="botao botao-primario"
                  onClick={() => pronto.instalador !== null && aoAtualizar(pronto.instalador)}
                  disabled={bloqueado || rodando}
                >
                  <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Atualizar agora
                </button>
              </div>
            </>
          )}
        </div>
      )}

      {saida.linhas.length > 0 &&
        (rodando || falhou ? (
          <>
            {falhou && <p className="legenda">Últimas linhas da saída:</p>}
            <pre className="saida-build mono" ref={saidaRef} onScroll={aoRolar} tabIndex={0} aria-label="Saída do build">
              {saida.linhas.join("\n")}
            </pre>
          </>
        ) : (
          <details>
            <summary className="legenda">Ver a saída do build ({saida.linhas.length} linhas)</summary>
            <pre className="saida-build mono" tabIndex={0} aria-label="Saída do build">
              {saida.linhas.join("\n")}
            </pre>
          </details>
        ))}
      <Retorno retorno={retorno} />
    </div>
  );
}
