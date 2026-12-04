import { useId, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CheckCircle2,
  FileOutput,
  FileSearch,
  FolderOpen,
  Lock,
  ShieldCheck,
  TriangleAlert,
} from "lucide-react";
import "../../estilos/segredos.css";
import { escolherPasta, mensagemDeErro } from "../../api";
import {
  abrirPastaDocumento,
  preencherDocumentoUi,
  validarModeloDocumento,
  type ResultadoPreenchimento,
  type ResultadoValidacaoModelo,
} from "../../editor/apiExportacao";
import {
  EXTENSOES_MODELO,
  caminhoPrevistoDocumento,
  detectarFormatoModelo,
  formatosSaidaPara,
  nomeBaseDoModelo,
  podeGerarDocumento,
  podeValidarModelo,
  resumirValidacaoModelo,
  rotuloFormatoDocumento,
  type FormatoSaidaDocumento,
} from "./gerarDocumento";

const CHAVE_PASTA_GERAR = "aie2.gerarDocumento.pasta";

function lerPastaLembrada(): string | null {
  try {
    return localStorage.getItem(CHAVE_PASTA_GERAR);
  } catch {
    return null;
  }
}

function lembrarPasta(pasta: string): void {
  try {
    localStorage.setItem(CHAVE_PASTA_GERAR, pasta);
  } catch {
    // Sem armazenamento: o app só não lembra a pasta.
  }
}

/**
 * Seção "Gerar documento" do módulo Environment Keys: preenche arquivos modelo
 * (`.html`, `.md`, `.txt`, `.json`, `.docx`, `.xlsx`) com os agrupamentos do cofre,
 * valida referências via `dry_run` e grava em `.7z` protegido ou em claro no destino.
 */
export function SecaoGerarDocumento() {
  const idSecao = useId();
  const [caminhoModelo, setCaminhoModelo] = useState("");
  const [formatoSaida, setFormatoSaida] = useState<FormatoSaidaDocumento | null>(null);
  const [nomeArquivo, setNomeArquivo] = useState("");
  const [pastaDestino, setPastaDestino] = useState<string | null>(lerPastaLembrada);
  const [proteger, setProteger] = useState(true);
  const [sobrescrever, setSobrescrever] = useState(false);

  const [validando, setValidando] = useState(false);
  const [validacao, setValidacao] = useState<ResultadoValidacaoModelo | null>(null);
  const [gerando, setGerando] = useState(false);
  const [resultado, setResultado] = useState<ResultadoPreenchimento | null>(null);
  const [erro, setErro] = useState<string | null>(null);

  const formatoOrigem = detectarFormatoModelo(caminhoModelo);
  const formatosDisponiveis = formatosSaidaPara(formatoOrigem);
  const formatoEfetivo =
    formatoSaida !== null && formatosDisponiveis.includes(formatoSaida)
      ? formatoSaida
      : (formatosDisponiveis[0] ?? null);

  const ocupado = validando || gerando;
  const estadoValidar = podeValidarModelo({ caminhoModelo, formatoOrigem });
  const estadoGerar = podeGerarDocumento({
    caminhoModelo,
    formatoOrigem,
    formatoSaida: formatoEfetivo,
    pastaDestino,
    validacao,
  });

  const destinoPrevisto = caminhoPrevistoDocumento({
    caminhoModelo,
    nomeArquivo,
    pastaDestino,
    formatoSaida: formatoEfetivo,
    proteger,
  });

  async function escolherModelo() {
    setErro(null);
    try {
      const escolha = await open({
        multiple: false,
        directory: false,
        title: "Escolher arquivo modelo",
        filters: [
          {
            name: "Modelos de documento",
            extensions: [...EXTENSOES_MODELO, "htm"],
          },
        ],
      });
      if (typeof escolha !== "string") return;
      const novaOrigem = detectarFormatoModelo(escolha);
      const opcoes = formatosSaidaPara(novaOrigem);
      setCaminhoModelo(escolha);
      setFormatoSaida(opcoes[0] ?? null);
      setValidacao(null);
      setResultado(null);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }

  async function escolherDestino() {
    setErro(null);
    try {
      const escolhida = await escolherPasta("Escolha a pasta de destino");
      if (escolhida !== null) {
        setPastaDestino(escolhida);
        lembrarPasta(escolhida);
      }
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }

  async function validar() {
    if (!estadoValidar.pode) return;
    setValidando(true);
    setErro(null);
    setResultado(null);
    try {
      const res = await validarModeloDocumento({
        origem: caminhoModelo,
        formato_saida: formatoEfetivo,
      });
      setValidacao(res);
    } catch (e) {
      setValidacao(null);
      setErro(mensagemDeErro(e));
    } finally {
      setValidando(false);
    }
  }

  async function gerar() {
    if (!estadoGerar.pode || pastaDestino === null || formatoEfetivo === null) return;
    setGerando(true);
    setErro(null);
    try {
      const res = await preencherDocumentoUi({
        origem: caminhoModelo,
        pasta_destino: pastaDestino,
        nome_arquivo: nomeArquivo.trim() === "" ? null : nomeArquivo.trim(),
        formato_saida: formatoEfetivo,
        sobrescrever,
        proteger,
      });
      setResultado(res);
    } catch (e) {
      setResultado(null);
      setErro(mensagemDeErro(e));
    } finally {
      setGerando(false);
    }
  }

  async function aoAbrirPastaResultado() {
    if (!resultado?.caminho) return;
    try {
      await abrirPastaDocumento(resultado.caminho);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }

  return (
    <section className="secao" id="seg-gerar-documento">
      <div className="env-secao-topo">
        <div className="env-secao-titulo">
          <h2>Gerar documento</h2>
          <p className="legenda">
            Preencha um arquivo modelo (<code>.html</code>, <code>.md</code>, <code>.txt</code>,{" "}
            <code>.json</code>, <code>.docx</code> ou <code>.xlsx</code>) com os campos dos seus
            agrupamentos. Os valores ficam apenas neste computador.
          </p>
        </div>
      </div>

      <div className="cartao gerar-doc-bloco">
        <div className="grupo-campo">
          <span className="rotulo">Arquivo modelo</span>
          <div className="gerar-doc-arquivo-linha">
            <code className="mono gerar-doc-caminho" title={caminhoModelo || undefined}>
              {caminhoModelo || "Nenhum arquivo selecionado"}
            </code>
            <button
              type="button"
              className="botao"
              disabled={ocupado}
              onClick={() => void escolherModelo()}
            >
              <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
              Escolher modelo
            </button>
          </div>
          <p className="legenda">
            Use referências como <code className="env-referencia">{"{{Grupo.campo}}"}</code> ou{" "}
            <code className="env-referencia">{"{{group:Grupo:campo}}"}</code> no modelo.
          </p>
        </div>

        {formatosDisponiveis.length > 0 && (
          <fieldset className="grupo-campo" disabled={ocupado}>
            <legend className="rotulo">Formato de saída</legend>
            <div className="modal-painel-nota-segmentos" role="radiogroup" aria-label="Formato de saída">
              {formatosDisponiveis.map((fmt) => (
                <label
                  key={fmt}
                  className="modal-painel-nota-segmento"
                  data-marcado={formatoEfetivo === fmt ? "true" : undefined}
                >
                  <input
                    type="radio"
                    name={`${idSecao}-formato`}
                    value={fmt}
                    checked={formatoEfetivo === fmt}
                    onChange={() => {
                      setFormatoSaida(fmt);
                      setValidacao(null);
                      setResultado(null);
                    }}
                  />
                  {rotuloFormatoDocumento(fmt)}
                </label>
              ))}
            </div>
          </fieldset>
        )}

        <div className="grupo-campo">
          <label className="rotulo" htmlFor={`${idSecao}-nome`}>
            Nome do arquivo gerado (opcional)
          </label>
          <input
            id={`${idSecao}-nome`}
            className="campo"
            type="text"
            disabled={ocupado}
            placeholder={caminhoModelo ? nomeBaseDoModelo(caminhoModelo) : "Mesmo nome do modelo"}
            value={nomeArquivo}
            onChange={(e) => {
              setNomeArquivo(e.target.value);
              setResultado(null);
            }}
          />
        </div>

        <div className="grupo-campo">
          <span className="rotulo">Pasta de destino</span>
          <div className="gerar-doc-arquivo-linha">
            <code className="mono gerar-doc-caminho" title={pastaDestino ?? undefined}>
              {destinoPrevisto}
            </code>
            <button
              type="button"
              className="botao"
              disabled={ocupado}
              onClick={() => void escolherDestino()}
            >
              <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
              Escolher pasta
            </button>
          </div>
        </div>

        <fieldset className="grupo-campo exportar-protecao" disabled={ocupado}>
          <legend className="rotulo">Proteção e gravação</legend>
          <label className="opcao">
            <input
              type="checkbox"
              checked={proteger}
              onChange={(e) => {
                setProteger(e.target.checked);
                setResultado(null);
              }}
            />
            Proteger em .7z com senha aleatória
          </label>
          {proteger ? (
            <p className="legenda">
              Recomendado. Gera um arquivo <code>.7z</code> AES-256 e exibe a senha temporária no
              canto inferior direito enquanto o cofre estiver destravado.
            </p>
          ) : (
            <p className="legenda exportar-aviso">
              <TriangleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
              Sem proteção, o documento sai aberto no destino com os valores reais.
            </p>
          )}
          <label className="opcao">
            <input
              type="checkbox"
              checked={sobrescrever}
              onChange={(e) => setSobrescrever(e.target.checked)}
            />
            Sobrescrever arquivo existente no destino
          </label>
        </fieldset>

        <div className="linha-botoes">
          <button
            type="button"
            className="botao"
            disabled={ocupado || !estadoValidar.pode}
            title={estadoValidar.motivo ?? undefined}
            onClick={() => void validar()}
          >
            <FileSearch className="icone-sm" strokeWidth={1.75} aria-hidden />
            {validando ? "Validando..." : "Validar referências"}
          </button>
          <button
            type="button"
            className="botao botao-primario"
            disabled={ocupado || !estadoGerar.pode}
            title={estadoGerar.motivo ?? undefined}
            onClick={() => void gerar()}
          >
            <FileOutput className="icone-sm" strokeWidth={1.75} aria-hidden />
            {gerando ? "Gerando..." : "Gerar documento"}
          </button>
        </div>
        {estadoGerar.motivo && !erro && (
          <p className="legenda">{estadoGerar.motivo}</p>
        )}

        {erro && (
          <p className="erro" role="alert">
            {erro}
          </p>
        )}

        {validacao && (
          <div
            className={`gerar-doc-validacao ${validacao.valido ? "gerar-doc-validacao-ok" : "gerar-doc-validacao-erro"}`}
            role={validacao.valido ? "status" : "alert"}
          >
            <div className="gerar-doc-validacao-topo">
              {validacao.valido ? (
                <ShieldCheck className="icone-md" strokeWidth={1.75} aria-hidden />
              ) : (
                <TriangleAlert className="icone-md" strokeWidth={1.75} aria-hidden />
              )}
              <strong>{resumirValidacaoModelo(validacao)}</strong>
            </div>
            {validacao.valido && validacao.chaves_usadas.length > 0 && (
              <div className="gerar-doc-lista-chaves">
                {validacao.chaves_usadas.map((chave) => (
                  <code key={chave} className="env-referencia">
                    {chave}
                  </code>
                ))}
              </div>
            )}
            {!validacao.valido && validacao.problemas.length > 0 && (
              <ul className="gerar-doc-lista-problemas">
                {validacao.problemas.map((p, idx) => (
                  <li key={`${p.referencia}-${idx}`}>
                    <code className="env-referencia">{p.referencia}</code>: {p.motivo}
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}

        {resultado && !resultado.dry_run && (
          <div className="gerar-doc-resultado" role="status">
            <div className="gerar-doc-validacao-topo">
              <CheckCircle2 className="icone-md exportar-sucesso" strokeWidth={1.75} aria-hidden />
              <strong>
                Documento gerado ({resultado.trocadas}{" "}
                {resultado.trocadas === 1 ? "variável trocada" : "variáveis trocadas"})
              </strong>
            </div>
            {resultado.caminho && (
              <code className="mono gerar-doc-caminho">{resultado.caminho}</code>
            )}
            {resultado.protegido && (
              <p className="legenda gerar-doc-aviso-senha">
                <Lock className="icone-sm" strokeWidth={1.75} aria-hidden />
                A senha aleatória do arquivo .7z apareceu no aviso do canto inferior direito.
              </p>
            )}
            {resultado.caminho && (
              <div className="linha-botoes">
                <button
                  type="button"
                  className="botao botao-compacto"
                  onClick={() => void aoAbrirPastaResultado()}
                >
                  <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Abrir pasta
                </button>
              </div>
            )}
          </div>
        )}
      </div>
    </section>
  );
}
