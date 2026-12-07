import { useCallback, useEffect, useState } from "react";
import { RefreshCw, RotateCcw } from "lucide-react";
import {
  estadoModulosNativos,
  mensagemDeErro,
  reconstruirIndiceCofre,
  type DetalheVaultSearch,
  type EstadoModuloNativo,
} from "../../api";
import { mensagemAtualizado } from "../../componentes/estadoFormulario";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { formatarMomento } from "../../formatos";
import { formatarDuracaoIndice } from "../valoresConfig";
import { Carregando } from "./comum";

/** Intervalo, em ms, entre as leituras automáticas enquanto o índice ainda está sendo montado. */
const INTERVALO_INDEXANDO_MS = 2000;

const formatoNumero = new Intl.NumberFormat("pt-BR");

const PASTAS_IGNORADAS_PADRAO: { pasta: string; motivo: string }[] = [
  { pasta: ".obsidian", motivo: "Configurações, plugins e caches internos do Obsidian." },
  { pasta: ".git", motivo: "Histórico e objetos internos do controle de versão Git." },
  { pasta: ".trash", motivo: "Lixeira local de notas removidas do cofre." },
  { pasta: ".claude", motivo: "Arquivos locais de sessão, comandos e ajustes do Claude." },
  { pasta: "scratch", motivo: "Rascunhos e arquivos temporários de trabalho." },
  { pasta: "node_modules / target", motivo: "Dependências instaladas e artefatos de compilação em pastas de projeto." },
];

export function SecaoIndice() {
  const [modulos, setModulos] = useState<EstadoModuloNativo[]>([]);
  const [carregando, setCarregando] = useState(true);
  const [reconstruindo, setReconstruindo] = useState(false);
  const retorno = useRetorno();
  const { mostrarErro, mostrarSucesso, limpar } = retorno;

  const carregar = useCallback(
    async (manual: boolean) => {
      setCarregando(true);
      try {
        setModulos(await estadoModulosNativos());
        if (manual) mostrarSucesso(mensagemAtualizado(new Date()));
        else limpar();
      } catch (e) {
        mostrarErro(mensagemDeErro(e));
      } finally {
        setCarregando(false);
      }
    },
    [limpar, mostrarErro, mostrarSucesso],
  );

  const reconstruir = useCallback(async () => {
    limpar();
    setReconstruindo(true);
    const inicio = performance.now();
    try {
      const novos = await reconstruirIndiceCofre();
      const decorrido = Math.round(performance.now() - inicio);
      setModulos(novos);
      const novoDetalhe = novos.find((m) => m.modulo === "ai-vault-search")?.detalhe as
        | Partial<DetalheVaultSearch>
        | undefined;
      const notas = formatoNumero.format(novoDetalhe?.notas ?? 0);
      const arquivos = formatoNumero.format(novoDetalhe?.arquivos ?? 0);
      const duracaoMs =
        typeof novoDetalhe?.ultima_duracao_ms === "number" ? novoDetalhe.ultima_duracao_ms : decorrido;
      const tempo = formatarDuracaoIndice(duracaoMs);
      mostrarSucesso(`Índice atualizado: ${notas} notas e ${arquivos} arquivos em ${tempo}.`);
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setReconstruindo(false);
    }
  }, [limpar, mostrarErro, mostrarSucesso]);

  useEffect(() => {
    void carregar(false);
  }, [carregar]);

  const modulo = modulos.find((m) => m.modulo === "ai-vault-search");
  const detalhe = modulo?.detalhe as Partial<DetalheVaultSearch> | undefined;
  const excluidasCofre = Array.isArray(detalhe?.excluidas) ? detalhe.excluidas : [];
  const indexando = modulo?.aberto === true && detalhe !== undefined && detalhe.pronto === false;
  const ocupado = carregando || reconstruindo || indexando;

  // Enquanto indexa, relê o estado sozinho para o usuário ver o número crescer.
  useEffect(() => {
    if (!indexando) return;
    const id = window.setInterval(() => {
      void estadoModulosNativos()
        .then(setModulos)
        .catch(() => undefined);
    }, INTERVALO_INDEXANDO_MS);
    return () => window.clearInterval(id);
  }, [indexando]);

  return (
    <section className="secao-config" id="cfg-indice">
      <p className="legenda">
        O índice mantém em memória e em SQLite (<span className="mono">indice-cofre.sqlite</span>) as notas, cabeçalhos,
        propriedades, tags, links de saída, menções e o texto extraído de documentos (<span className="mono">.docx</span>
        , <span className="mono">.pdf</span>, <span className="mono">.xlsx</span> e <span className="mono">.csv</span>).
        Ele alimenta a busca rápida na barra lateral, o grafo, as consultas e as tools dos agentes (como{" "}
        <span className="mono">search</span>, <span className="mono">find</span> e{" "}
        <span className="mono">get_section</span>), atualizando-se sozinho sempre que um arquivo muda no cofre.
      </p>
      {carregando && !modulo && <Carregando />}
      {modulo && (
        <div className="cartao cartao-agente">
          <h3>{modulo.nome}</h3>
          {modulo.aberto && detalhe ? (
            <>
              <div className="metricas">
                <p>
                  <strong className="metrica-valor">{formatoNumero.format(detalhe.notas ?? 0)}</strong>
                  <span className="legenda"> notas</span>
                </p>
                <p>
                  <strong className="metrica-valor">{formatoNumero.format(detalhe.arquivos ?? 0)}</strong>
                  <span className="legenda"> arquivos</span>
                </p>
              </div>
              <p role="status" aria-live="polite">
                <span className={detalhe.pronto && !reconstruindo ? "texto-sucesso" : "aviso"}>
                  {reconstruindo
                    ? "Reindexando o cofre..."
                    : detalhe.pronto
                      ? "Pronto"
                      : "Indexando... o estado se atualiza sozinho"}
                </span>
              </p>
              <p className="legenda">
                Última atualização:{" "}
                {detalhe.ultima_atualizacao ? formatarMomento(detalhe.ultima_atualizacao) : "ainda não houve"}
                {typeof detalhe.ultima_duracao_ms === "number"
                  ? ` (${formatarDuracaoIndice(detalhe.ultima_duracao_ms)})`
                  : ""}
              </p>
              {detalhe.erro && (
                <p className="erro" role="alert">
                  {detalhe.erro}
                </p>
              )}
            </>
          ) : (
            <p className={modulo.erro ? "erro" : "descricao"}>
              {modulo.erro ?? "O índice abre quando o app é destravado. Destrave o app para usar a busca."}
            </p>
          )}
          <div className="linha-botoes">
            {modulo.aberto && (
              <button
                className="botao botao-primario"
                type="button"
                disabled={ocupado}
                onClick={() => void reconstruir()}
              >
                <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
                {reconstruindo ? "Atualizando índice..." : "Atualizar índice"}
              </button>
            )}
            <button className="botao" type="button" disabled={ocupado} onClick={() => void carregar(true)}>
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Recarregar estado
            </button>
          </div>
          <p className="legenda">
            Atualizar índice refaz a reindexação real das notas e arquivos do disco; Recarregar estado só relê os
            números mostrados acima.
          </p>
          <Retorno retorno={retorno} />
        </div>
      )}
      <div className="cartao cartao-agente">
        <h3>Pastas excluídas do índice</h3>
        {excluidasCofre.length > 0 ? (
          <>
            <p className="legenda">
              Pastas do cofre configuradas para ficar fora do índice (lidas de{" "}
              <span className="mono">.obsidian/plugins/ai-vault-search/data.json</span>):
            </p>
            <ul className="lista-simples lista-ajuda" aria-label="Pastas excluídas configuradas no cofre">
              {excluidasCofre.map((pasta) => (
                <li key={pasta}>
                  <span className="mono">{pasta}</span>
                </li>
              ))}
            </ul>
          </>
        ) : (
          <p className="legenda">
            Nenhuma pasta extra do cofre foi excluída além das pastas técnicas ignoradas automaticamente abaixo.
          </p>
        )}
        <p className="legenda">
          Pastas técnicas sempre ignoradas para evitar lentidão e resultados irrelevantes nas buscas:
        </p>
        <ul className="lista-simples lista-ajuda" aria-label="Pastas técnicas ignoradas automaticamente">
          {PASTAS_IGNORADAS_PADRAO.map((item) => (
            <li key={item.pasta}>
              <span className="mono">{item.pasta}</span> — <span className="legenda">{item.motivo}</span>
            </li>
          ))}
        </ul>
      </div>
      {!carregando && !modulo && <Retorno retorno={retorno} />}
    </section>
  );
}
