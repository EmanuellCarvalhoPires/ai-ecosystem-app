import { useId, useState, type KeyboardEvent, type ReactNode } from "react";
import { FolderOpen, Plus, Trash2 } from "lucide-react";
import { mensagemDeErro } from "../api";
import { idsDeApoio, itemJaExiste } from "./estadoFormulario";

/** O que o controle (input, select...) recebe do `Campo` para ligar rótulo, erro e ajuda. */
export interface PropsControle {
  id: string;
  "aria-invalid"?: true;
  "aria-describedby"?: string;
  onBlur?: () => void;
}

/**
 * Campo de formulário: rótulo, ajuda e erro junto ao controle, com `aria-invalid` e `aria-describedby`.
 * O controle vem como função, para receber as propriedades de acessibilidade.
 */
export function Campo({
  id,
  rotulo,
  ajuda,
  erro,
  aoSair,
  children,
}: {
  id: string;
  rotulo: string;
  ajuda?: ReactNode;
  erro?: string;
  aoSair?: () => void;
  children: (controle: PropsControle) => ReactNode;
}) {
  const controle: PropsControle = {
    id,
    "aria-invalid": erro ? true : undefined,
    "aria-describedby": idsDeApoio(id, ajuda !== undefined, Boolean(erro)),
    onBlur: aoSair,
  };
  return (
    <div className={erro ? "grupo-campo campo-com-erro" : "grupo-campo"}>
      <label className="rotulo" htmlFor={id}>
        {rotulo}
      </label>
      {ajuda !== undefined && (
        <p className="legenda" id={`${id}-ajuda`}>
          {ajuda}
        </p>
      )}
      {children(controle)}
      <p className="erro-campo" id={erro ? `${id}-erro` : undefined} role={erro ? "alert" : undefined}>
        {erro ?? ""}
      </p>
    </div>
  );
}

/** Caixa de marcar com rótulo e uma linha de ajuda explicando o efeito. */
export function CampoOpcao({
  id,
  rotulo,
  ajuda,
  marcado,
  aoMudar,
  desabilitado,
}: {
  id: string;
  rotulo: string;
  ajuda?: ReactNode;
  marcado: boolean;
  aoMudar: (marcado: boolean) => void;
  desabilitado?: boolean;
}) {
  return (
    <div className="campo-opcao">
      <label className="opcao" htmlFor={id}>
        <input
          id={id}
          type="checkbox"
          checked={marcado}
          disabled={desabilitado}
          aria-describedby={ajuda !== undefined ? `${id}-ajuda` : undefined}
          onChange={(e) => aoMudar(e.target.checked)}
        />
        {rotulo}
      </label>
      {ajuda !== undefined && (
        <p className="legenda" id={`${id}-ajuda`}>
          {ajuda}
        </p>
      )}
    </div>
  );
}

/**
 * Lista editável (pastas, notas): cada item com botão de remover que diz qual item remove,
 * e um campo para acrescentar com Enter, validado na hora. As mudanças só valem ao salvar o formulário.
 */
export function ListaEditavel({
  id: idExterno,
  erro: erroExterno,
  rotulo,
  ajuda,
  itens,
  aoMudar,
  vazio,
  placeholder,
  rotuloAdicionar,
  monoespaco = false,
  validarItem,
  aoEscolher,
  rotuloEscolher = "Escolher pasta",
  detalheItem,
  desabilitado,
}: {
  /** Id do campo de texto (o formulário usa para levar o foco até o erro). */
  id?: string;
  /** Erro vindo da validação do formulário (ao salvar); aparece junto ao campo. */
  erro?: string;
  rotulo: string;
  ajuda?: ReactNode;
  itens: string[];
  aoMudar: (itens: string[]) => void;
  vazio: string;
  placeholder?: string;
  rotuloAdicionar: string;
  monoespaco?: boolean;
  /** Devolve a mensagem de erro, ou null se o valor pode entrar. */
  validarItem?: (valor: string) => string | null;
  /** Abre o seletor de pasta; devolve o caminho escolhido ou null. */
  aoEscolher?: () => Promise<string | null>;
  rotuloEscolher?: string;
  /** Conteúdo extra exibido ao lado de cada item (ex.: selo de validação da pasta). */
  detalheItem?: (item: string) => ReactNode;
  desabilitado?: boolean;
}) {
  const idInterno = useId().replace(/[^A-Za-z0-9_-]/g, "");
  const id = idExterno ?? idInterno;
  const [texto, setTexto] = useState("");
  const [erroLocal, setErro] = useState<string | null>(null);
  const erro = erroLocal ?? erroExterno ?? null;

  function tentarAdicionar(valorBruto: string): boolean {
    const valor = valorBruto.trim();
    if (valor === "") {
      setErro("Digite um valor antes de adicionar.");
      return false;
    }
    if (itemJaExiste(itens, valor)) {
      setErro("Esse item já está na lista.");
      return false;
    }
    const problema = validarItem?.(valor) ?? null;
    if (problema !== null) {
      setErro(problema);
      return false;
    }
    setErro(null);
    aoMudar([...itens, valor]);
    return true;
  }

  function aoTeclar(e: KeyboardEvent<HTMLInputElement>) {
    // Enter aqui acrescenta o item; sem isto ele salvaria o formulário inteiro.
    if (e.key === "Enter") {
      e.preventDefault();
      if (tentarAdicionar(texto)) setTexto("");
    }
  }

  async function escolher() {
    if (!aoEscolher) return;
    try {
      const escolha = await aoEscolher();
      if (escolha) tentarAdicionar(escolha);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }

  const apoio = idsDeApoio(id, ajuda !== undefined, erro !== null);

  return (
    <div className={erro ? "grupo-campo campo-com-erro" : "grupo-campo"}>
      <span className="rotulo" id={`${id}-rotulo`}>
        {rotulo}
      </span>
      {ajuda !== undefined && (
        <p className="legenda" id={`${id}-ajuda`}>
          {ajuda}
        </p>
      )}
      {itens.length === 0 ? (
        <p className="legenda">{vazio}</p>
      ) : (
        <ul className="lista-simples lista-editavel" aria-labelledby={`${id}-rotulo`}>
          {itens.map((item) => (
            <li key={item}>
              <span className={monoespaco ? "mono" : undefined} title={item}>
                {item}
              </span>
              {detalheItem?.(item)}
              <button
                className="botao botao-icone"
                type="button"
                disabled={desabilitado}
                aria-label={`Remover ${item}`}
                title="Remover da lista"
                onClick={() => aoMudar(itens.filter((x) => x !== item))}
              >
                <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="filtros">
        <input
          id={id}
          className={monoespaco ? "campo mono" : "campo"}
          type="text"
          placeholder={placeholder}
          aria-label={rotuloAdicionar}
          aria-invalid={erro !== null ? true : undefined}
          aria-describedby={apoio}
          value={texto}
          disabled={desabilitado}
          onChange={(e) => {
            setTexto(e.target.value);
            setErro(null);
          }}
          onKeyDown={aoTeclar}
        />
        <button
          className="botao"
          type="button"
          disabled={desabilitado}
          onClick={() => {
            if (tentarAdicionar(texto)) setTexto("");
          }}
        >
          <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
          {rotuloAdicionar}
        </button>
        {aoEscolher && (
          <button className="botao" type="button" disabled={desabilitado} onClick={() => void escolher()}>
            <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
            {rotuloEscolher}
          </button>
        )}
      </div>
      <p className="erro-campo" id={erro !== null ? `${id}-erro` : undefined} role={erro !== null ? "alert" : undefined}>
        {erro ?? ""}
      </p>
    </div>
  );
}
