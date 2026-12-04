import { useEffect, useId, useState } from "react";
import { CircleAlert, Cpu, Download, LoaderCircle, RotateCcw, Star, Trash2, TriangleAlert, X } from "lucide-react";
import { mensagemDeErro } from "../../api";
import { confirmar } from "../comum/Modal";
import { avisar } from "../comum/avisos";
import {
  buscaAtivarModelo,
  buscaCancelarInstalacao,
  buscaEstado,
  buscaInstalar,
  buscaRemoverModelo,
  ouvirInstalacao,
  type EstadoBusca,
  type ModeloResumo,
  type ProgressoInstalacao,
} from "./apiBusca";
import {
  formatarBytes,
  instalacaoEmAndamento,
  percentual,
  resumoHardware,
  textoEtapaInstalacao,
} from "./estadoBusca";

/** Modelo que começa marcado: o ativo, senão o sugerido para o computador, senão o primeiro. */
function modeloInicial(catalogo: readonly ModeloResumo[]): string {
  return (catalogo.find((m) => m.ativo) ?? catalogo.find((m) => m.sugerido) ?? catalogo[0])?.id ?? "";
}

/**
 * Escolha, download e troca do modelo da IA local (AIE-61). Mostra todas as opções do catálogo com
 * a sugestão pelo hardware, o progresso do download e, depois, a troca entre os já instalados.
 * `compacto` é a versão das Configurações; `permitirRemover` só fora do chat (a remoção pede
 * confirmação, e o chat já é um modal).
 */
export function InstalacaoBusca({
  estado,
  aoAtualizar,
  compacto = false,
  permitirRemover = false,
}: {
  estado: EstadoBusca;
  aoAtualizar: (estado: EstadoBusca) => void;
  compacto?: boolean;
  permitirRemover?: boolean;
}) {
  const nome = useId();
  const [escolhido, setEscolhido] = useState(() => modeloInicial(estado.catalogo));
  const [progresso, setProgresso] = useState<ProgressoInstalacao | null>(estado.instalacao);
  const [ocupado, setOcupado] = useState(false);

  useEffect(() => {
    let ativo = true;
    let soltar: (() => void) | null = null;
    void ouvirInstalacao((p) => {
      if (!ativo) return;
      setProgresso(p);
      if (p.etapa === "concluido" || p.etapa === "erro" || p.etapa === "cancelado") {
        void buscaEstado()
          .then((e) => {
            if (ativo) aoAtualizar(e);
          })
          .catch(() => undefined);
        if (p.etapa === "concluido") avisar("IA local instalada.", { tipo: "sucesso" });
      }
    }).then((f) => {
      if (ativo) soltar = f;
      else f();
    });
    return () => {
      ativo = false;
      soltar?.();
    };
  }, [aoAtualizar]);

  const andamento = instalacaoEmAndamento(progresso);
  const modelo = estado.catalogo.find((m) => m.id === escolhido) ?? null;

  async function instalar() {
    if (modelo === null) return;
    setOcupado(true);
    setProgresso({ etapa: "modelo", modelo_id: modelo.id, baixados: 0, total: modelo.tamanho_bytes, mensagem: "" });
    try {
      await buscaInstalar(modelo.id);
    } catch (e: unknown) {
      setProgresso({ etapa: "erro", modelo_id: modelo.id, baixados: 0, total: 0, mensagem: mensagemDeErro(e) });
    } finally {
      setOcupado(false);
    }
  }

  async function cancelar() {
    try {
      await buscaCancelarInstalacao();
    } catch (e: unknown) {
      avisar(`Não foi possível cancelar: ${mensagemDeErro(e)}`, { tipo: "erro" });
    }
  }

  async function usar(id: string) {
    setOcupado(true);
    try {
      aoAtualizar(await buscaAtivarModelo(id));
      avisar("Modelo trocado.", { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível trocar o modelo: ${mensagemDeErro(e)}`, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  async function remover(m: ModeloResumo) {
    const ok = await confirmar({
      titulo: `Remover ${m.nome}?`,
      texto: `O arquivo de ${formatarBytes(m.tamanho_bytes)} sai deste computador. Para usar de novo, será preciso baixar outra vez.`,
      rotuloConfirmar: "Remover modelo",
      perigo: true,
    });
    if (!ok) return;
    setOcupado(true);
    try {
      aoAtualizar(await buscaRemoverModelo(m.id));
      avisar("Modelo removido.", { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível remover o modelo: ${mensagemDeErro(e)}`, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  const botaoPrincipal =
    modelo === null ? null : modelo.instalado ? (
      !modelo.ativo && (
        <button type="button" className="botao botao-primario" disabled={ocupado || andamento} onClick={() => void usar(modelo.id)}>
          Usar este modelo
        </button>
      )
    ) : (
      <button type="button" className="botao botao-primario" disabled={ocupado || andamento} onClick={() => void instalar()}>
        <Download className="icone-sm" aria-hidden />
        Baixar e instalar ({formatarBytes(modelo.tamanho_bytes)})
      </button>
    );

  return (
    <div className={compacto ? "busca-instalacao busca-instalacao-compacta" : "busca-instalacao"}>
      {!compacto && (
        <div className="busca-instalacao-topo">
          <h3 className="busca-instalacao-titulo">Instale a IA local</h3>
          <p className="descricao">
            Ela roda neste computador, sem internet e sem conta. Escolha um modelo: quanto maior, melhor a resposta e mais
            memória ele usa. Dá para trocar depois.
          </p>
        </div>
      )}
      <p className="busca-hardware">
        <Cpu className="icone-sm" aria-hidden />
        {resumoHardware(estado.hardware)}
      </p>

      <div className="busca-modelos" role="radiogroup" aria-label="Modelo da IA local">
        {estado.catalogo.map((m) => {
          const marcado = m.id === escolhido;
          return (
            <label key={m.id} className={`busca-modelo${marcado ? " is-marcado" : ""}`}>
              <input
                type="radio"
                name={nome}
                value={m.id}
                checked={marcado}
                disabled={andamento}
                onChange={() => setEscolhido(m.id)}
              />
              <span className="busca-modelo-corpo">
                <span className="busca-modelo-linha">
                  <span className="busca-modelo-nome">{m.nome}</span>
                  {m.sugerido && (
                    <span className="busca-selo busca-selo-destaque">
                      <Star className="icone-sm" aria-hidden />
                      Sugerido para este computador
                    </span>
                  )}
                  {m.ativo && m.instalado && <span className="busca-selo">Em uso</span>}
                  {m.instalado && !m.ativo && <span className="busca-selo">Baixado</span>}
                </span>
                <span className="busca-modelo-meta">
                  <span>Download de {formatarBytes(m.tamanho_bytes)}</span>
                  <span>Memória recomendada: {m.ram_recomendada_gb} GB</span>
                  <span>{m.parametros} parâmetros</span>
                </span>
                {m.descricao && <span className="busca-modelo-descricao">{m.descricao}</span>}
                {m.aviso && (
                  <span className="busca-alerta busca-alerta-linha">
                    <TriangleAlert className="icone-sm" aria-hidden />
                    <span>{m.aviso}</span>
                  </span>
                )}
              </span>
              {permitirRemover && m.instalado && (
                <button
                  type="button"
                  className="botao botao-icone busca-modelo-remover"
                  disabled={ocupado || andamento}
                  aria-label={`Remover ${m.nome}`}
                  title="Remover o modelo deste computador"
                  onClick={(e) => {
                    e.preventDefault();
                    void remover(m);
                  }}
                >
                  <Trash2 className="icone-sm" aria-hidden />
                </button>
              )}
            </label>
          );
        })}
      </div>

      <div role="status" aria-live="polite" className="busca-progresso-area">
        {progresso !== null && progresso.etapa !== "concluido" && (
          <div className={`busca-progresso busca-progresso-${progresso.etapa}`}>
            <div className="busca-progresso-linha">
              {andamento && <LoaderCircle className="icone-sm busca-girando" aria-hidden />}
              {progresso.etapa === "erro" && <CircleAlert className="icone-sm" aria-hidden />}
              <span className="busca-progresso-texto">{textoEtapaInstalacao(progresso)}</span>
              {andamento && progresso.total > 0 && (
                <span className="busca-progresso-numeros">
                  {formatarBytes(progresso.baixados)} de {formatarBytes(progresso.total)} ({percentual(progresso.baixados, progresso.total)}%)
                </span>
              )}
            </div>
            {andamento && (
              <progress
                className="busca-barra"
                max={progresso.total > 0 ? progresso.total : undefined}
                value={progresso.total > 0 ? progresso.baixados : undefined}
                aria-label={textoEtapaInstalacao(progresso)}
              />
            )}
            {progresso.mensagem && <p className={progresso.etapa === "erro" ? "erro" : "legenda"}>{progresso.mensagem}</p>}
          </div>
        )}
      </div>

      <div className="linha-botoes">
        {andamento ? (
          <button type="button" className="botao" onClick={() => void cancelar()}>
            <X className="icone-sm" aria-hidden />
            Cancelar download
          </button>
        ) : progresso?.etapa === "erro" && modelo !== null && !modelo.instalado ? (
          <button type="button" className="botao botao-primario" disabled={ocupado} onClick={() => void instalar()}>
            <RotateCcw className="icone-sm" aria-hidden />
            Tentar de novo
          </button>
        ) : (
          botaoPrincipal
        )}
      </div>
      {!compacto && (
        <p className="legenda">
          O download continua de onde parou se a internet cair. O app confere o tamanho e a assinatura (SHA-256) do arquivo
          antes de usar. Modelos ficam em <span className="mono">{estado.pasta_modelos}</span>.
        </p>
      )}
    </div>
  );
}
