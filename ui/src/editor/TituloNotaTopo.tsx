import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Pencil } from "lucide-react";
import { mensagemDeErro } from "../api";
import { caminhoRenomeado, erroDeNome } from "../arquivos/arvore";
import { arquivoRenomear } from "../navegacao/apiNavegacao";

/** Extrai o título visível da nota (nome do arquivo sem extensão `.md`). */
export function tituloDeCaminho(caminho: string): string {
  const corte = Math.max(caminho.lastIndexOf("/"), caminho.lastIndexOf("\\"));
  const arquivo = caminho.slice(corte + 1);
  return arquivo.replace(/\.md$/i, "");
}

/** Valida o nome editado no topo da nota (vazio, caracteres proibidos ou extensão vazia). */
export function validarTituloNota(nome: string): string | null {
  const aparado = nome.trim();
  const base = aparado.replace(/\.md$/i, "");
  if (base.trim() === "") {
    return "O nome da nota não pode ficar vazio.";
  }
  const erroBase = erroDeNome(base);
  if (erroBase) return erroBase;
  return erroDeNome(aparado);
}

export interface PropsTituloNotaTopo {
  caminho: string;
  desabilitado?: boolean;
  aoSalvarAntes?: () => Promise<boolean>;
  aoMudarCaminho?: (caminhoAntigo: string, novoCaminho: string) => void;
  aoFocarEditor?: () => void;
}

/** Título editável exibido no topo do corpo da nota (nos modos Preview e Fonte). */
export function TituloNotaTopo({
  caminho,
  desabilitado = false,
  aoSalvarAntes,
  aoMudarCaminho,
  aoFocarEditor,
}: PropsTituloNotaTopo) {
  const tituloAtual = tituloDeCaminho(caminho);
  const [caminhoEditado, setCaminhoEditado] = useState<string | null>(null);
  const [rascunho, setRascunho] = useState(tituloAtual);
  const [erro, setErro] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const botaoRef = useRef<HTMLButtonElement | null>(null);
  const cancelandoRef = useRef(false);
  const confirmandoRef = useRef(false);

  const editando = caminhoEditado === caminho && !desabilitado;

  useEffect(() => {
    if (!editando) return;
    const campo = inputRef.current;
    if (!campo) return;
    campo.focus();
    campo.select();
  }, [editando]);

  function iniciarEdicao() {
    if (desabilitado || salvando) return;
    cancelandoRef.current = false;
    confirmandoRef.current = false;
    setRascunho(tituloAtual);
    setErro(null);
    setCaminhoEditado(caminho);
  }

  function cancelarEdicao(devolverFocoAoBotao: boolean) {
    cancelandoRef.current = true;
    setCaminhoEditado(null);
    setRascunho(tituloAtual);
    setErro(null);
    requestAnimationFrame(() => {
      cancelandoRef.current = false;
      if (devolverFocoAoBotao) botaoRef.current?.focus();
    });
  }

  async function confirmarEdicao(focarEditorApos: boolean) {
    if (confirmandoRef.current || cancelandoRef.current) return;

    const aparado = rascunho.trim();
    if (aparado === "" && !focarEditorApos) {
      cancelarEdicao(false);
      return;
    }

    const msgErro = validarTituloNota(aparado);
    if (msgErro !== null) {
      setErro(msgErro);
      if (focarEditorApos) inputRef.current?.focus();
      return;
    }

    const novoCaminho = caminhoRenomeado(caminho, aparado, false);
    if (novoCaminho === caminho) {
      setCaminhoEditado(null);
      setErro(null);
      if (focarEditorApos) requestAnimationFrame(() => aoFocarEditor?.());
      return;
    }

    confirmandoRef.current = true;
    setSalvando(true);
    setErro(null);
    try {
      if (aoSalvarAntes) {
        const salvo = await aoSalvarAntes();
        if (!salvo) {
          setErro("Salve ou resolva as pendências da nota antes de renomear.");
          return;
        }
      }
      const relatorio = await arquivoRenomear(caminho, novoCaminho);
      setCaminhoEditado(null);
      setErro(null);
      aoMudarCaminho?.(caminho, relatorio.para);
      if (focarEditorApos) {
        requestAnimationFrame(() => aoFocarEditor?.());
      }
    } catch (e: unknown) {
      setErro(mensagemDeErro(e));
    } finally {
      confirmandoRef.current = false;
      setSalvando(false);
    }
  }

  function aoTeclarInput(evento: KeyboardEvent<HTMLInputElement>) {
    if (evento.key === "Enter" || evento.key === "ArrowDown") {
      evento.preventDefault();
      evento.stopPropagation();
      void confirmarEdicao(true);
    } else if (evento.key === "Escape") {
      evento.preventDefault();
      evento.stopPropagation();
      cancelarEdicao(true);
    }
  }

  function aoTeclarBotao(evento: KeyboardEvent<HTMLButtonElement>) {
    if (evento.key === "ArrowDown") {
      evento.preventDefault();
      evento.stopPropagation();
      aoFocarEditor?.();
    }
  }

  return (
    <div className="titulo-nota-topo">
      {editando ? (
        <input
          ref={inputRef}
          type="text"
          className="titulo-nota-input"
          aria-label="Título da nota"
          aria-invalid={erro !== null}
          value={rascunho}
          disabled={salvando}
          onChange={(e) => {
            setRascunho(e.target.value);
            if (erro !== null) setErro(null);
          }}
          onBlur={() => {
            if (!cancelandoRef.current) void confirmarEdicao(false);
          }}
          onKeyDown={aoTeclarInput}
        />
      ) : (
        <button
          ref={botaoRef}
          type="button"
          className="titulo-nota-botao"
          aria-label={desabilitado ? tituloAtual : `Renomear nota ${tituloAtual}`}
          disabled={desabilitado}
          onClick={iniciarEdicao}
          onKeyDown={aoTeclarBotao}
        >
          <span className="titulo-nota-texto">{tituloAtual}</span>
          {!desabilitado ? <Pencil className="lucide titulo-nota-icone" aria-hidden /> : null}
        </button>
      )}
      {erro !== null ? (
        <p className="titulo-nota-erro" role="alert">
          {erro}
        </p>
      ) : null}
    </div>
  );
}
