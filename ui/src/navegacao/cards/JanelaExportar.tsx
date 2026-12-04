// Diálogo "Exportar nota com valores" (AIE-70): troca as variáveis pelos valores no backend e grava
// o arquivo no destino escolhido (DOCX, PDF, MD, TXT ou HTML), com `.7z` e senha por padrão. A IA
// recebe só o caminho do arquivo. A senha não é guardada: aparece aqui e na conclusão, nada mais.
import { useEffect, useId, useRef, useState } from "react";
import { Check, CircleCheck, Copy, Download, Eye, EyeOff, FolderOpen, RefreshCw, TriangleAlert } from "lucide-react";
import { escolherPasta, mensagemDeErro } from "../../api";
import { Modal } from "../../componentes/Modal";
import type { AgrupamentoResumo, Sensibilidade } from "../../telas/segredos/apiAgrupamentos";
import {
  exportarNotaComValores,
  gerarSenhaExportacao,
  type ResultadoExportacao,
} from "../../editor/apiExportacao";
import {
  FORMATOS_EXPORTACAO,
  ROTULO_FORCA,
  SENHA_MINIMA,
  caminhoCurto,
  forcaDaSenha,
  fraseSubstituicao,
  nomeDoArquivoExportado,
  podeExportar,
  resumirSubstituicao,
  tiposPadrao,
  tituloDoCaminho,
  variaveisPorTipo,
  type FormatoExportacao,
  type ModoSenha,
} from "../../editor/variaveisNota";
import { SeletorTiposDado } from "./SeletorTiposDado";

const CHAVE_PASTA = "aie2.exportacao.pasta";
const DURACAO_COPIADO_MS = 2000;

function lerPastaLembrada(): string | null {
  try {
    return localStorage.getItem(CHAVE_PASTA);
  } catch {
    return null;
  }
}

function lembrarPasta(pasta: string): void {
  try {
    localStorage.setItem(CHAVE_PASTA, pasta);
  } catch {
    // Sem armazenamento: o app só não lembra a pasta.
  }
}

type Fase =
  | { tipo: "editando" }
  | { tipo: "exportando" }
  | { tipo: "concluido"; resultado: ResultadoExportacao; senha: string | null }
  | { tipo: "erro"; mensagem: string };

/** Copia para a área de transferência; se a API moderna falhar, tenta o comando antigo. */
async function copiar(texto: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(texto);
    return true;
  } catch {
    // Segue para o plano B.
  }
  const campo = document.createElement("textarea");
  campo.value = texto;
  campo.setAttribute("readonly", "");
  campo.style.position = "fixed";
  campo.style.opacity = "0";
  document.body.appendChild(campo);
  campo.select();
  try {
    return document.execCommand("copy");
  } catch {
    return false;
  } finally {
    campo.remove();
  }
}

/** Botão que copia e mostra "Copiado" por 2 s. */
function BotaoCopiarTexto({
  texto,
  rotulo,
  rotuloCopiado = "Copiado",
  aoCopiar,
  desabilitado,
}: {
  texto: string;
  rotulo: string;
  rotuloCopiado?: string;
  aoCopiar?: () => void;
  desabilitado?: boolean;
}) {
  const [copiado, setCopiado] = useState(false);
  const timer = useRef<number | null>(null);
  useEffect(
    () => () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    },
    [],
  );
  async function aoClicar() {
    if (!(await copiar(texto))) return;
    setCopiado(true);
    aoCopiar?.();
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setCopiado(false), DURACAO_COPIADO_MS);
  }
  return (
    <button type="button" className="botao botao-compacto" disabled={desabilitado} onClick={() => void aoClicar()}>
      {copiado ? <Check className="icone-sm" strokeWidth={1.75} aria-hidden /> : <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />}
      {copiado ? rotuloCopiado : rotulo}
    </button>
  );
}

export function JanelaExportar({
  caminhoNota,
  texto,
  agrupamentos,
  grupo,
  aoFechar,
}: {
  caminhoNota: string;
  /** Texto atual da nota (com as referências). */
  texto: string;
  agrupamentos: AgrupamentoResumo[];
  grupo: string | null;
  aoFechar: () => void;
}) {
  const idTitulo = useId();
  const idDescricao = useId();
  const idSenha = useId();
  const [formato, setFormato] = useState<FormatoExportacao>("docx");
  const [tipos, setTipos] = useState<Sensibilidade[]>(tiposPadrao);
  const [proteger, setProteger] = useState(true);
  const [modoSenha, setModoSenha] = useState<ModoSenha>("aleatoria");
  const [senhaAleatoria, setSenhaAleatoria] = useState("");
  const [senhaDigitada, setSenhaDigitada] = useState("");
  const [mostrarDigitada, setMostrarDigitada] = useState(false);
  const [senhaCopiada, setSenhaCopiada] = useState(false);
  const [pasta, setPasta] = useState<string | null>(lerPastaLembrada);
  const [fase, setFase] = useState<Fase>({ tipo: "editando" });
  const [erroSenha, setErroSenha] = useState<string | null>(null);

  const titulo = tituloDoCaminho(caminhoNota);
  const nomeBase = nomeDoArquivoExportado(titulo, grupo);
  const variaveis = variaveisPorTipo(texto, agrupamentos);
  const resumo = resumirSubstituicao(texto, agrupamentos, tipos);
  const senhaAtual = modoSenha === "aleatoria" ? senhaAleatoria : senhaDigitada;
  const ocupado = fase.tipo === "exportando";

  async function sortearSenha() {
    setErroSenha(null);
    setSenhaCopiada(false);
    try {
      setSenhaAleatoria(await gerarSenhaExportacao());
    } catch (erro) {
      setErroSenha(mensagemDeErro(erro));
    }
  }

  // A senha aleatória nasce com o diálogo e só vale depois de copiada.
  useEffect(() => {
    void sortearSenha();
  }, []);

  const liberacao = podeExportar({
    formato,
    protegerComSenha: proteger,
    modoSenha,
    senha: senhaAtual,
    senhaCopiada,
    pastaDestino: pasta,
    referenciasSemValor: resumo.semValor.length,
    tiposEscolhidos: tipos.length,
  });

  const extensaoSaida = proteger ? "7z" : formato;
  const destinoExibido = `${pasta === null ? "…" : caminhoCurto(pasta)}\\${nomeBase}.${extensaoSaida}`;

  async function aoEscolherPasta() {
    try {
      const escolhida = await escolherPasta("Escolha a pasta de destino");
      if (escolhida !== null) {
        setPasta(escolhida);
        lembrarPasta(escolhida);
      }
    } catch (erro) {
      setFase({ tipo: "erro", mensagem: mensagemDeErro(erro) });
    }
  }

  async function aoExportar() {
    if (!liberacao.pode || pasta === null) return;
    setFase({ tipo: "exportando" });
    try {
      const resultado = await exportarNotaComValores({
        texto,
        nome_base: nomeBase,
        formato,
        tipos,
        pasta_destino: pasta,
        senha: proteger ? senhaAtual : null,
      });
      setFase({ tipo: "concluido", resultado, senha: proteger ? senhaAtual : null });
    } catch (erro) {
      setFase({ tipo: "erro", mensagem: mensagemDeErro(erro) });
    }
  }

  const forca = forcaDaSenha(senhaDigitada);

  if (fase.tipo === "concluido") {
    const { resultado, senha } = fase;
    return (
      <Modal idTitulo={idTitulo} aoFechar={aoFechar} classeModal="modal-painel-nota modal-exportar">
        <div className="modal-painel-nota-topo">
          <h2 id={idTitulo} className="titulo-com-icone">
            <CircleCheck className="icone-md exportar-sucesso" strokeWidth={1.75} aria-hidden />
            Exportação concluída
          </h2>
          <p className="descricao" role="status">
            {resultado.trocadas === 1 ? "1 referência foi trocada" : `${resultado.trocadas} referências foram trocadas`}
            {resultado.mantidas > 0 ? ` e ${resultado.mantidas} ficou como referência` : ""}.
          </p>
        </div>
        <div className="grupo-campo">
          <span className="rotulo">Arquivo</span>
          <code className="mono exportar-caminho">{resultado.caminho}</code>
          <div className="linha-botoes">
            <BotaoCopiarTexto texto={resultado.caminho} rotulo="Copiar caminho" />
          </div>
          <p className="legenda">Passe só este caminho para a IA. Ela nunca recebe os valores.</p>
        </div>
        {senha !== null ? (
          <div className="grupo-campo">
            <span className="rotulo">Senha</span>
            <code className="mono exportar-senha">{senha}</code>
            <div className="linha-botoes">
              <BotaoCopiarTexto texto={senha} rotulo="Copiar senha" />
            </div>
            <p className="legenda">Esta é a última vez que a senha aparece. O app não a guarda.</p>
          </div>
        ) : null}
        <div className="linha-botoes modal-painel-nota-rodape">
          <button type="button" className="botao botao-primario" data-foco-inicial onClick={aoFechar}>
            Fechar
          </button>
        </div>
      </Modal>
    );
  }

  return (
    <Modal
      idTitulo={idTitulo}
      idDescricao={idDescricao}
      aoFechar={ocupado ? () => undefined : aoFechar}
      classeModal="modal-painel-nota modal-exportar"
    >
      <div className="modal-painel-nota-topo">
        <h2 id={idTitulo} className="titulo-com-icone">
          <Download className="icone-md" strokeWidth={1.75} aria-hidden />
          Exportar nota com valores
        </h2>
        <p className="descricao" id={idDescricao}>
          {titulo}
          {grupo ? `, agrupamento ${grupo}` : ""}. A IA recebe só o caminho do arquivo, nunca os valores.
        </p>
      </div>

      <fieldset className="grupo-campo" disabled={ocupado}>
        <legend className="rotulo">Formato</legend>
        <div className="modal-painel-nota-segmentos" role="radiogroup" aria-label="Formato do arquivo">
          {FORMATOS_EXPORTACAO.map((f) => (
            <label key={f.id} className="modal-painel-nota-segmento" data-marcado={formato === f.id ? "true" : undefined}>
              <input
                type="radio"
                name={`${idTitulo}-formato`}
                value={f.id}
                checked={formato === f.id}
                data-foco-inicial={f.id === "docx" ? true : undefined}
                onChange={() => setFormato(f.id)}
              />
              {f.rotulo}
            </label>
          ))}
        </div>
      </fieldset>

      <SeletorTiposDado
        escolhidos={tipos}
        variaveis={variaveis}
        aoMudar={setTipos}
        desabilitado={ocupado}
      />

      <fieldset className="grupo-campo exportar-protecao" disabled={ocupado}>
        <legend className="rotulo">Proteção do arquivo</legend>
        <label className="opcao">
          <input type="checkbox" checked={proteger} onChange={(e) => setProteger(e.target.checked)} />
          Compactar em .7z com senha
        </label>
        <p className="legenda">Recomendado. O arquivo só abre com a senha, e o app não a guarda.</p>

        {proteger ? (
          <div className="exportar-senha-bloco">
            <div className="modal-painel-nota-segmentos" role="radiogroup" aria-label="Origem da senha">
              <label className="modal-painel-nota-segmento" data-marcado={modoSenha === "aleatoria" ? "true" : undefined}>
                <input type="radio" name={`${idTitulo}-modo`} checked={modoSenha === "aleatoria"} onChange={() => setModoSenha("aleatoria")} />
                Senha aleatória
              </label>
              <label className="modal-painel-nota-segmento" data-marcado={modoSenha === "digitada" ? "true" : undefined}>
                <input type="radio" name={`${idTitulo}-modo`} checked={modoSenha === "digitada"} onChange={() => setModoSenha("digitada")} />
                Digitar a senha
              </label>
            </div>

            {modoSenha === "aleatoria" ? (
              <>
                <div className="exportar-senha-linha">
                  <code
                    className="mono exportar-senha"
                    id={idSenha}
                    aria-label="Senha aleatória"
                    onCopy={() => senhaAleatoria !== "" && setSenhaCopiada(true)}
                  >
                    {senhaAleatoria === "" ? "Gerando..." : senhaAleatoria}
                  </code>
                  <button type="button" className="botao botao-compacto" disabled={ocupado} onClick={() => void sortearSenha()}>
                    <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Gerar outra
                  </button>
                  <BotaoCopiarTexto
                    texto={senhaAleatoria}
                    rotulo="Copiar"
                    desabilitado={senhaAleatoria === "" || ocupado}
                    aoCopiar={() => setSenhaCopiada(true)}
                  />
                </div>
                <p className="legenda">Copie a senha agora. O app não a guarda: sem ela o arquivo não abre.</p>
                {erroSenha !== null ? (
                  <p className="erro-campo" role="alert">
                    {erroSenha}
                  </p>
                ) : null}
              </>
            ) : (
              <>
                <div className="exportar-senha-linha">
                  <input
                    id={idSenha}
                    className="campo"
                    type={mostrarDigitada ? "text" : "password"}
                    autoComplete="new-password"
                    aria-label="Senha do arquivo"
                    aria-describedby={`${idSenha}-ajuda`}
                    value={senhaDigitada}
                    onChange={(e) => setSenhaDigitada(e.target.value)}
                  />
                  <button
                    type="button"
                    className="botao botao-compacto"
                    aria-label={mostrarDigitada ? "Ocultar a senha" : "Mostrar a senha"}
                    aria-pressed={mostrarDigitada}
                    onClick={() => setMostrarDigitada((v) => !v)}
                  >
                    {mostrarDigitada ? <EyeOff className="icone-sm" strokeWidth={1.75} aria-hidden /> : <Eye className="icone-sm" strokeWidth={1.75} aria-hidden />}
                  </button>
                  {forca !== "vazia" ? (
                    <span className={`exportar-forca exportar-forca-${forca}`} role="status">
                      {ROTULO_FORCA[forca]}
                    </span>
                  ) : null}
                </div>
                <p className="legenda" id={`${idSenha}-ajuda`}>
                  Mínimo de {SENHA_MINIMA} caracteres. Anote a senha: o app não a guarda.
                </p>
              </>
            )}
          </div>
        ) : (
          <p className="legenda exportar-aviso">
            <TriangleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
            Sem senha, o arquivo sai aberto no destino com os valores reais.
          </p>
        )}
      </fieldset>

      <div className="grupo-campo">
        <span className="rotulo">Salvar em</span>
        <div className="exportar-destino">
          <code className="mono exportar-caminho" title={pasta ?? undefined}>
            {destinoExibido}
          </code>
          <button type="button" className="botao botao-compacto" disabled={ocupado} onClick={() => void aoEscolherPasta()}>
            <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
            Escolher pasta
          </button>
        </div>
      </div>

      <p className="legenda" role="status">
        {fraseSubstituicao(resumo)}
        {liberacao.motivo !== null ? ` ${liberacao.motivo}` : ""}
      </p>

      {fase.tipo === "erro" ? (
        <p className="erro-campo" role="alert">
          {fase.mensagem}
        </p>
      ) : null}

      <div className="linha-botoes modal-painel-nota-rodape">
        <button type="button" className="botao" disabled={ocupado} onClick={aoFechar}>
          Cancelar
        </button>
        <button
          type="button"
          className="botao botao-primario"
          disabled={!liberacao.pode || ocupado}
          aria-busy={ocupado}
          onClick={() => void aoExportar()}
        >
          {ocupado ? "Exportando..." : "Exportar"}
        </button>
      </div>
    </Modal>
  );
}
