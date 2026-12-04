// Diálogos "Criar board Kanban" e "Criar canvas" do menu de contexto de uma pasta da árvore (AIE-60).
// O Kanban pede nome, chave (conferida contra os outros quadros) e as colunas; o canvas pede só o nome.
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { ChevronDown, ChevronUp, CircleCheck, Plus, Trash2 } from "lucide-react";
import "./arvore.css";
import { mensagemDeErro } from "../api";
import { arquivoTextoCriar } from "../consultas/apiConsultas";
import { Campo } from "../componentes/Campo";
import { Modal } from "../componentes/Modal";
import { kanbanCriarQuadro, kanbanDonoDaChave } from "../telas/kanban/apiKanban";
import { TAMANHO_MAXIMO_CHAVE, sugerirChave, validarFormatoChave } from "../telas/kanban/chaveQuadro";
import { invalidarQuadros } from "../telas/kanban/quadrosConhecidos";
import {
  CANVAS_VAZIO,
  adicionarColuna,
  alternarConclusao,
  colunasIniciais,
  colunasParaEnvio,
  erroDeNomeNovo,
  errosDasColunas,
  moverColuna,
  nomeSemExtensao,
  removerColuna,
  renomearColuna,
  type ColunaEditavel,
} from "./novoItem";

/** Atraso para só consultar a chave depois que o usuário para de digitar. */
const ATRASO_CHAVE_MS = 300;

/** Texto "em {pasta}" para o cabeçalho dos diálogos ("" é a raiz do cofre). */
function descricaoPasta(pasta: string): string {
  return pasta === "" ? "na raiz do cofre" : `em ${pasta}`;
}

/** Estado da conferência da chave contra os outros quadros do cofre. */
type EstadoChave =
  | { tipo: "livre" }
  | { tipo: "conferindo" }
  | { tipo: "em-uso"; dono: string }
  | { tipo: "falha" };

/** Diálogo para criar um board Kanban dentro da pasta. */
export function ModalNovoKanban({
  pasta,
  nomesNaPasta,
  aoCriado,
  aoFechar,
}: {
  /** Pasta onde o board nasce ("" é a raiz do cofre). */
  pasta: string;
  /** Nomes (com extensão) que já estão na pasta. */
  nomesNaPasta: ReadonlySet<string>;
  /** Chamado com o caminho do board criado. */
  aoCriado: (caminho: string) => void;
  aoFechar: () => void;
}) {
  const idTitulo = useId();
  const idNome = useId();
  const idChave = useId();
  const idColunas = useId();
  const idErroGeral = useId();
  const [nome, setNome] = useState("");
  const [chave, setChave] = useState("");
  // Enquanto o usuário não mexe na chave, ela acompanha o nome.
  const [chaveEditada, setChaveEditada] = useState(false);
  const [colunas, setColunas] = useState<ColunaEditavel[]>(colunasIniciais);
  const [tentou, setTentou] = useState(false);
  const [nomeTocado, setNomeTocado] = useState(false);
  const [chaveTocada, setChaveTocada] = useState(false);
  const [estadoChave, setEstadoChave] = useState<EstadoChave>({ tipo: "livre" });
  const [erroGeral, setErroGeral] = useState<string | null>(null);
  const [criando, setCriando] = useState(false);
  const listaRef = useRef<HTMLUListElement>(null);
  const focarColunaRef = useRef<number | null>(null);

  const nomeLimpo = nomeSemExtensao(nome, ".md");
  const erroNome = erroDeNomeNovo(nomeLimpo, ".md", nomesNaPasta, "um arquivo");
  const validacaoChave = validarFormatoChave(chave);
  const errosColunas = errosDasColunas(colunas);

  // Confere a chave contra os outros quadros, com atraso, só quando o formato é válido.
  const chaveParaConferir = validacaoChave.ok ? validacaoChave.chave : null;
  useEffect(() => {
    if (chaveParaConferir === null) {
      setEstadoChave({ tipo: "livre" });
      return;
    }
    let ativo = true;
    setEstadoChave({ tipo: "conferindo" });
    const tempo = window.setTimeout(() => {
      kanbanDonoDaChave(chaveParaConferir)
        .then((dono) => {
          if (ativo) setEstadoChave(dono === null ? { tipo: "livre" } : { tipo: "em-uso", dono });
        })
        .catch(() => {
          if (ativo) setEstadoChave({ tipo: "falha" });
        });
    }, ATRASO_CHAVE_MS);
    return () => {
      ativo = false;
      window.clearTimeout(tempo);
    };
  }, [chaveParaConferir]);

  // Depois de acrescentar uma coluna, o foco vai para o nome dela.
  useEffect(() => {
    const id = focarColunaRef.current;
    if (id === null) return;
    focarColunaRef.current = null;
    listaRef.current?.querySelector<HTMLInputElement>(`input[data-coluna-id="${id}"]`)?.focus();
  }, [colunas.length]);

  function aoMudarNome(valor: string) {
    setNome(valor);
    setErroGeral(null);
    if (!chaveEditada) setChave(valor.trim() === "" ? "" : sugerirChave(nomeSemExtensao(valor, ".md")));
  }

  function aoMudarChave(valor: string) {
    setChaveEditada(true);
    setChave(valor.replace(/[^A-Za-z]/g, "").slice(0, TAMANHO_MAXIMO_CHAVE));
    setErroGeral(null);
  }

  function aoAdicionarColuna() {
    const proxima = adicionarColuna(colunas);
    focarColunaRef.current = proxima[proxima.length - 1].id;
    setColunas(proxima);
    setErroGeral(null);
  }

  /** Mensagem do campo da chave, ou null quando ela pode ser usada. */
  function erroDaChave(): string | null {
    if (!validacaoChave.ok) return validacaoChave.mensagem;
    if (estadoChave.tipo === "em-uso") {
      return `A chave "${validacaoChave.chave}" já é usada pelo board "${estadoChave.dono}". Escolha outra.`;
    }
    return null;
  }

  async function aoEnviar(evento?: FormEvent) {
    evento?.preventDefault();
    if (criando) return;
    setTentou(true);
    setErroGeral(null);
    if (erroNome !== null) {
      document.getElementById(idNome)?.focus();
      return;
    }
    if (!validacaoChave.ok || estadoChave.tipo === "em-uso") {
      document.getElementById(idChave)?.focus();
      return;
    }
    if (errosColunas.geral !== null || errosColunas.porId.size > 0) {
      const primeira = colunas.find((c) => errosColunas.porId.has(c.id));
      if (primeira) {
        listaRef.current?.querySelector<HTMLInputElement>(`input[data-coluna-id="${primeira.id}"]`)?.focus();
      }
      return;
    }
    setCriando(true);
    try {
      const quadro = await kanbanCriarQuadro(pasta, nomeLimpo.trim(), validacaoChave.chave, colunasParaEnvio(colunas));
      invalidarQuadros();
      aoCriado(quadro.filePath);
    } catch (erro) {
      // O backend barra a chave repetida; mostra a mensagem no campo da chave, não a do servidor.
      let dono: string | null;
      try {
        dono = await kanbanDonoDaChave(validacaoChave.chave);
      } catch {
        dono = null;
      }
      if (dono !== null) {
        setEstadoChave({ tipo: "em-uso", dono });
        setChaveTocada(true);
        document.getElementById(idChave)?.focus();
      } else {
        setErroGeral(mensagemDeErro(erro));
      }
      setCriando(false);
    }
  }

  const mostrarErroNome = (tentou || nomeTocado) && erroNome !== null;
  const erroChave = erroDaChave();
  const mostrarErroChave = (tentou || chaveTocada || estadoChave.tipo === "em-uso") && erroChave !== null;
  let ajudaChave = `Prefixo dos tickets, de 1 a ${TAMANHO_MAXIMO_CHAVE} letras (por exemplo, ${
    validacaoChave.ok ? validacaoChave.chave : "PROJ"
  }-1). Cada board precisa de uma chave própria.`;
  if (!mostrarErroChave && estadoChave.tipo === "conferindo") ajudaChave = "Conferindo se a chave está livre...";
  else if (!mostrarErroChave && estadoChave.tipo === "livre" && validacaoChave.ok) {
    ajudaChave = `A chave "${validacaoChave.chave}" está livre.`;
  } else if (estadoChave.tipo === "falha") {
    ajudaChave = "Não foi possível conferir a chave agora; o app confere de novo ao criar.";
  }

  return (
    <Modal idTitulo={idTitulo} aoFechar={aoFechar} focoInicial="[data-foco-inicial]" classeModal="modal-novo-item modal-novo-kanban">
      <form className="novo-item-form" onSubmit={(e) => void aoEnviar(e)} noValidate>
        <div className="novo-item-topo">
          <h2 id={idTitulo}>Criar board Kanban</h2>
          <p className="descricao">O board será criado {descricaoPasta(pasta)}.</p>
        </div>

        <Campo id={idNome} rotulo="Nome" erro={mostrarErroNome ? (erroNome ?? undefined) : undefined}>
          {(controle) => (
            <input
              {...controle}
              type="text"
              className="campo"
              data-foco-inicial
              autoComplete="off"
              spellCheck={false}
              placeholder="Ex.: Projetos 2026"
              value={nome}
              onChange={(e) => aoMudarNome(e.target.value)}
              onBlur={() => setNomeTocado(true)}
            />
          )}
        </Campo>

        <Campo id={idChave} rotulo="Chave" ajuda={ajudaChave} erro={mostrarErroChave ? (erroChave ?? undefined) : undefined}>
          {(controle) => (
            <input
              {...controle}
              type="text"
              className="campo novo-item-chave"
              autoComplete="off"
              spellCheck={false}
              maxLength={TAMANHO_MAXIMO_CHAVE}
              placeholder="PROJ"
              value={chave}
              onChange={(e) => aoMudarChave(e.target.value)}
              onBlur={() => setChaveTocada(true)}
            />
          )}
        </Campo>

        <fieldset className="novo-item-colunas" aria-describedby={idColunas}>
          <legend className="rotulo">Colunas</legend>
          <p className="legenda" id={idColunas}>
            Marque como conclusão as colunas onde o trabalho termina: os cards nelas ganham o botão de arquivar.
          </p>
          <ul className="novo-item-lista-colunas" ref={listaRef}>
            {colunas.map((coluna, indice) => {
              const erro = errosColunas.porId.get(coluna.id);
              const mostrarErro = erro !== undefined && (tentou || coluna.nome !== "");
              const idErro = `${idColunas}-erro-${coluna.id}`;
              return (
                <li key={coluna.id} className={mostrarErro ? "novo-item-coluna novo-item-coluna-erro" : "novo-item-coluna"}>
                  <input
                    type="text"
                    className="campo"
                    data-coluna-id={coluna.id}
                    aria-label={`Nome da coluna ${indice + 1}`}
                    aria-invalid={mostrarErro ? true : undefined}
                    aria-describedby={mostrarErro ? idErro : undefined}
                    autoComplete="off"
                    spellCheck={false}
                    placeholder="Nome da coluna"
                    value={coluna.nome}
                    onChange={(e) => setColunas((atual) => renomearColuna(atual, coluna.id, e.target.value))}
                  />
                  <button
                    type="button"
                    className="novo-item-conclusao"
                    aria-pressed={coluna.concluida}
                    title={
                      coluna.concluida
                        ? "Coluna de conclusão. Clique para desmarcar."
                        : "Marcar como coluna de conclusão."
                    }
                    onClick={() => setColunas((atual) => alternarConclusao(atual, coluna.id))}
                  >
                    <CircleCheck className="icone-md" strokeWidth={1.75} aria-hidden />
                    Conclusão
                  </button>
                  <button
                    type="button"
                    className="botao-icone-modulo"
                    aria-label={`Mover ${coluna.nome.trim() || `coluna ${indice + 1}`} para cima`}
                    title="Mover para cima"
                    disabled={indice === 0}
                    onClick={() => setColunas((atual) => moverColuna(atual, coluna.id, -1))}
                  >
                    <ChevronUp className="icone-md" strokeWidth={1.75} aria-hidden />
                  </button>
                  <button
                    type="button"
                    className="botao-icone-modulo"
                    aria-label={`Mover ${coluna.nome.trim() || `coluna ${indice + 1}`} para baixo`}
                    title="Mover para baixo"
                    disabled={indice === colunas.length - 1}
                    onClick={() => setColunas((atual) => moverColuna(atual, coluna.id, 1))}
                  >
                    <ChevronDown className="icone-md" strokeWidth={1.75} aria-hidden />
                  </button>
                  <button
                    type="button"
                    className="botao-icone-modulo"
                    aria-label={`Remover ${coluna.nome.trim() || `coluna ${indice + 1}`}`}
                    title="Remover coluna"
                    onClick={() => setColunas((atual) => removerColuna(atual, coluna.id))}
                  >
                    <Trash2 className="icone-md" strokeWidth={1.75} aria-hidden />
                  </button>
                  {mostrarErro && (
                    <p className="erro-campo novo-item-coluna-mensagem" id={idErro}>
                      {erro}
                    </p>
                  )}
                </li>
              );
            })}
          </ul>
          {errosColunas.geral !== null && (
            <p className="erro-campo" role="alert">
              {errosColunas.geral}
            </p>
          )}
          <button type="button" className="botao novo-item-adicionar" onClick={aoAdicionarColuna}>
            <Plus className="icone-md" strokeWidth={1.75} aria-hidden />
            Adicionar coluna
          </button>
        </fieldset>

        {erroGeral !== null && (
          <p className="erro-campo" id={idErroGeral} role="alert">
            {erroGeral}
          </p>
        )}

        <div className="linha-botoes linha-botoes-fim">
          <button type="button" className="botao" onClick={aoFechar} disabled={criando}>
            Cancelar
          </button>
          <button type="submit" className="botao botao-primario" disabled={criando}>
            {criando ? "Criando..." : "Criar board"}
          </button>
        </div>
      </form>
    </Modal>
  );
}

/** Diálogo para criar um canvas vazio dentro da pasta. */
export function ModalNovoCanvas({
  pasta,
  nomesNaPasta,
  aoCriado,
  aoFechar,
}: {
  /** Pasta onde o canvas nasce ("" é a raiz do cofre). */
  pasta: string;
  /** Nomes (com extensão) que já estão na pasta. */
  nomesNaPasta: ReadonlySet<string>;
  /** Chamado com o caminho do canvas criado. */
  aoCriado: (caminho: string) => void;
  aoFechar: () => void;
}) {
  const idTitulo = useId();
  const idNome = useId();
  const [nome, setNome] = useState("");
  const [tocado, setTocado] = useState(false);
  const [erroGeral, setErroGeral] = useState<string | null>(null);
  const [criando, setCriando] = useState(false);

  const nomeLimpo = nomeSemExtensao(nome, ".canvas");
  const erroNome = erroDeNomeNovo(nomeLimpo, ".canvas", nomesNaPasta, "um arquivo");

  async function aoEnviar(evento?: FormEvent) {
    evento?.preventDefault();
    if (criando) return;
    setTocado(true);
    setErroGeral(null);
    if (erroNome !== null) {
      document.getElementById(idNome)?.focus();
      return;
    }
    setCriando(true);
    try {
      const nomeArquivo = `${nomeLimpo.trim()}.canvas`;
      const criado = await arquivoTextoCriar(pasta === "" ? nomeArquivo : `${pasta}/${nomeArquivo}`, CANVAS_VAZIO);
      aoCriado(criado.caminho);
    } catch (erro) {
      setErroGeral(mensagemDeErro(erro));
      setCriando(false);
    }
  }

  return (
    <Modal idTitulo={idTitulo} aoFechar={aoFechar} focoInicial="[data-foco-inicial]" classeModal="modal-novo-item">
      <form className="novo-item-form" onSubmit={(e) => void aoEnviar(e)} noValidate>
        <div className="novo-item-topo">
          <h2 id={idTitulo}>Criar canvas</h2>
          <p className="descricao">O canvas será criado vazio {descricaoPasta(pasta)} e abrirá em seguida.</p>
        </div>

        <Campo id={idNome} rotulo="Nome" erro={tocado && erroNome !== null ? erroNome : undefined}>
          {(controle) => (
            <input
              {...controle}
              type="text"
              className="campo"
              data-foco-inicial
              autoComplete="off"
              spellCheck={false}
              placeholder="Ex.: Mapa de ideias"
              value={nome}
              onChange={(e) => {
                setNome(e.target.value);
                setErroGeral(null);
              }}
              onBlur={() => setTocado(true)}
            />
          )}
        </Campo>

        {erroGeral !== null && (
          <p className="erro-campo" role="alert">
            {erroGeral}
          </p>
        )}

        <div className="linha-botoes linha-botoes-fim">
          <button type="button" className="botao" onClick={aoFechar} disabled={criando}>
            Cancelar
          </button>
          <button type="submit" className="botao botao-primario" disabled={criando}>
            {criando ? "Criando..." : "Criar canvas"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
