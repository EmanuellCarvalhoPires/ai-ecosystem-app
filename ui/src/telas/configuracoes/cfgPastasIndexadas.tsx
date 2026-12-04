import { useCallback, useEffect, useState } from "react";
import { FolderPlus, RefreshCw, RotateCcw, Trash2 } from "lucide-react";
import {
  adicionarPastaIndexada,
  escolherPasta,
  lerPastasIndexadas,
  mensagemDeErro,
  reindexarPastaIndexada,
  removerPastaIndexada,
  type EstadoPastaIndexada,
} from "../../api";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { formatarMomento } from "../../formatos";
import { Carregando } from "./comum";
import {
  algumaIndexando,
  descreverStatusPasta,
  detalheDaPasta,
  EXCLUSOES_FIXAS,
  INTERVALO_INDEXANDO_MS,
  textoArquivos,
  totalArquivos,
  validarNovaPasta,
} from "./pastasIndexadas";

function LinhaPasta({
  pasta,
  ocupado,
  aoReindexar,
  aoRemover,
}: {
  pasta: EstadoPastaIndexada;
  ocupado: boolean;
  aoReindexar: () => void;
  aoRemover: () => void;
}) {
  const selo = descreverStatusPasta(pasta.status);
  const detalhe = detalheDaPasta(pasta);
  return (
    <li className="pasta-indexada">
      <div className="pasta-indexada-topo">
        <span className="mono pasta-indexada-caminho" title={pasta.caminho}>
          {pasta.caminho}
        </span>
        <span className={selo.classe}>{selo.rotulo}</span>
      </div>
      <p className="legenda">
        {textoArquivos(pasta.arquivos)}
        {pasta.ultima_atualizacao ? ` · atualizado ${formatarMomento(pasta.ultima_atualizacao)}` : ""}
      </p>
      {detalhe && (
        <p className={pasta.status === "erro" ? "erro" : "legenda"} role={pasta.status === "erro" ? "alert" : undefined}>
          {detalhe}
        </p>
      )}
      <div className="linha-botoes">
        <button
          type="button"
          className="botao"
          disabled={ocupado || pasta.status === "aguardando"}
          onClick={aoReindexar}
        >
          <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
          Reindexar
        </button>
        <button
          type="button"
          className="botao"
          disabled={ocupado}
          onClick={aoRemover}
          aria-label={`Remover ${pasta.caminho}`}
        >
          <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
          Remover
        </button>
      </div>
    </li>
  );
}

export function SecaoPastasIndexadas() {
  const [pastas, setPastas] = useState<EstadoPastaIndexada[] | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const retorno = useRetorno();
  const { mostrarErro, mostrarSucesso, limpar } = retorno;

  const carregar = useCallback(
    async (manual: boolean) => {
      try {
        setPastas(await lerPastasIndexadas());
        if (manual) limpar();
      } catch (e) {
        mostrarErro(mensagemDeErro(e));
      }
    },
    [limpar, mostrarErro],
  );

  useEffect(() => {
    void carregar(false);
  }, [carregar]);

  // Enquanto alguma pasta indexa, relê o estado sozinho para o número crescer na tela.
  const indexando = pastas !== null && algumaIndexando(pastas);
  useEffect(() => {
    if (!indexando) return;
    const id = window.setInterval(() => {
      void lerPastasIndexadas()
        .then(setPastas)
        .catch(() => undefined);
    }, INTERVALO_INDEXANDO_MS);
    return () => window.clearInterval(id);
  }, [indexando]);

  async function executar(acao: () => Promise<EstadoPastaIndexada[]>, sucesso: string) {
    limpar();
    setOcupado(true);
    try {
      setPastas(await acao());
      mostrarSucesso(sucesso);
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  async function adicionar() {
    const escolhida = await escolherPasta("Escolha a pasta para indexar");
    if (escolhida === null) return;
    const erro = validarNovaPasta(escolhida, pastas ?? []);
    if (erro !== null) {
      mostrarErro(erro);
      return;
    }
    await executar(
      () => adicionarPastaIndexada(escolhida),
      "Pasta adicionada. A indexação roda em segundo plano.",
    );
  }

  return (
    <section className="secao-config" id="cfg-pastas-indexadas">
      <p className="legenda">
        O app indexa estas pastas do computador para as IAs acharem arquivos nelas sem varrer o disco a cada busca. Use{" "}
        <span className="mono">scope: "indexed"</span> (só estas pastas) ou <span className="mono">scope: "all"</span>{" "}
        (cofre e estas pastas) em <span className="mono">search</span>, <span className="mono">find</span> e{" "}
        <span className="mono">get_section</span>, ou informe em <span className="mono">folder</span> um caminho dentro
        delas. Sem isso, a busca continua só no cofre. Cada pasta é observada e se atualiza sozinha quando um arquivo muda.
      </p>
      {pastas === null && !retorno.erro && <Carregando />}
      {pastas !== null && (
        <div className="cartao cartao-agente">
          <div className="detalhe-chamada-topo">
            <h3>Pastas em uso</h3>
            <button type="button" className="botao" disabled={ocupado} onClick={() => void carregar(true)}>
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Recarregar estado
            </button>
          </div>
          {pastas.length === 0 ? (
            <p className="legenda">Nenhuma pasta indexada. Adicione uma pasta para a busca das IAs enxergar.</p>
          ) : (
            <>
              <p className="legenda" role="status" aria-live="polite">
                {pastas.length === 1 ? "1 pasta" : `${pastas.length} pastas`} com {textoArquivos(totalArquivos(pastas))}{" "}
                no índice.
              </p>
              <ul className="lista-simples lista-pastas-indexadas" aria-label="Pastas indexadas">
                {pastas.map((p) => (
                  <LinhaPasta
                    key={p.caminho}
                    pasta={p}
                    ocupado={ocupado}
                    aoReindexar={() =>
                      void executar(() => reindexarPastaIndexada(p.caminho), "Reindexação pedida. Ela roda em segundo plano.")
                    }
                    aoRemover={() =>
                      void executar(() => removerPastaIndexada(p.caminho), "Pasta removida do índice.")
                    }
                  />
                ))}
              </ul>
            </>
          )}
          <div className="linha-botoes">
            <button type="button" className="botao botao-primario" disabled={ocupado} onClick={() => void adicionar()}>
              <FolderPlus className="icone-sm" strokeWidth={1.75} aria-hidden />
              Adicionar pasta
            </button>
          </div>
          <Retorno retorno={retorno} />
        </div>
      )}
      {pastas === null && <Retorno retorno={retorno} />}
      <div className="cartao cartao-agente">
        <h3>O que fica de fora</h3>
        <ul className="lista-simples lista-ajuda">
          <li>
            Pastas{" "}
            {EXCLUSOES_FIXAS.map((nome, i) => (
              <span key={nome}>
                <span className="mono">{nome}</span>
                {i < EXCLUSOES_FIXAS.length - 1 ? ", " : ""}
              </span>
            ))}
            , ocultas (nome começando com ponto) e pastas de sistema.
          </li>
          <li>
            Tudo o que o <span className="mono">.gitignore</span> de cada pasta ignora.
          </li>
          <li>
            Arquivos de tipos que a busca não lê: só entram notas, código, texto, planilhas e documentos (os mesmos tipos do
            índice do cofre).
          </li>
          <li>Acima de 100.000 arquivos numa pasta, o índice guarda só os primeiros e a pasta aparece como Incompleto.</li>
        </ul>
      </div>
    </section>
  );
}
