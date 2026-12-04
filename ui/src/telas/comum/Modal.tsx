import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import { TriangleAlert, X } from "lucide-react";
import { Modal as ModalBase } from "../../componentes/Modal";

/** Propriedades da janela modal compartilhada das telas. */
export interface PropsModalComum {
  titulo: string;
  aoFechar: () => void;
  /** Largura máxima (número em px ou valor CSS). */
  largura?: number | string;
  /** Ancora o modal no topo (boolean) ou renderiza um conteúdo extra no topo do corpo. */
  topo?: boolean | ReactNode;
  /** Rodapé opcional (ex.: linha de botões de ação). */
  rodape?: ReactNode;
  /** Classes extras no container do modal. */
  classeModal?: string;
  children: ReactNode;
}

/**
 * Janela modal acessível com cabeçalho, botão de fechar, rodapé opcional e
 * fechamento por Escape ou clique no fundo escuro.
 */
export function Modal({
  titulo,
  aoFechar,
  largura,
  topo,
  rodape,
  classeModal,
  children,
}: PropsModalComum) {
  const idTitulo = useId();
  const ancorarNoTopo = typeof topo === "boolean" ? topo : false;
  const conteudoTopo = typeof topo === "boolean" ? undefined : topo;

  const estiloModal: CSSProperties | undefined =
    largura !== undefined
      ? { maxWidth: typeof largura === "number" ? `min(${largura}px, 92vw)` : largura }
      : undefined;

  return (
    <ModalBase
      idTitulo={idTitulo}
      aoFechar={aoFechar}
      fecharNoFundo
      topo={ancorarNoTopo}
      classeModal={classeModal ? `modal-comum ${classeModal}` : "modal-comum"}
      estiloModal={estiloModal}
    >
      <div className="modal-comum-cabecalho">
        <h2 id={idTitulo}>{titulo}</h2>
        <button
          type="button"
          className="botao-icone-modulo modal-comum-fechar"
          aria-label="Fechar"
          title="Fechar"
          onClick={aoFechar}
        >
          <X className="icone-md" strokeWidth={1.75} aria-hidden />
        </button>
      </div>
      {conteudoTopo !== undefined && <div className="modal-comum-topo">{conteudoTopo}</div>}
      <div className="modal-comum-corpo">{children}</div>
      {rodape !== undefined && <div className="modal-comum-rodape">{rodape}</div>}
    </ModalBase>
  );
}

/** Propriedades do diálogo de confirmação. */
export interface PropsModalConfirmacao {
  titulo: string;
  texto: string;
  rotuloConfirmar?: string;
  rotuloCancelar?: string;
  perigo?: boolean;
  aoConfirmar: () => void;
  aoCancelar: () => void;
}

/**
 * Diálogo acessível de confirmação: foco inicial no botão seguro, Escape cancela
 * e ação destrutiva deixa o destaque visual no botão de cancelar.
 */
export function ModalConfirmacao({
  titulo,
  texto,
  rotuloConfirmar = "Confirmar",
  rotuloCancelar = "Cancelar",
  perigo = false,
  aoConfirmar,
  aoCancelar,
}: PropsModalConfirmacao) {
  const idTitulo = useId();
  const idTexto = useId();

  return (
    <ModalBase
      papel="alertdialog"
      nivel="dialogo"
      idTitulo={idTitulo}
      idDescricao={idTexto}
      aoFechar={aoCancelar}
      focoInicial="[data-foco-inicial]"
    >
      <div className="grupo-titulo">
        <span className="selo-icone">
          <TriangleAlert className="icone-lg" strokeWidth={1.75} aria-hidden />
        </span>
        <h2 id={idTitulo}>{titulo}</h2>
        <p id={idTexto} className="aviso texto-quebra-linhas">
          {texto}
        </p>
      </div>
      <div className="linha-botoes linha-botoes-fim">
        <button
          data-foco-inicial
          className={perigo ? "botao botao-primario" : "botao"}
          type="button"
          onClick={aoCancelar}
        >
          {rotuloCancelar}
        </button>
        <button
          className={perigo ? "botao" : "botao botao-primario"}
          type="button"
          onClick={aoConfirmar}
        >
          {rotuloConfirmar}
        </button>
      </div>
    </ModalBase>
  );
}

/** Opções aceitas por `confirmar(opcoes)`. */
export interface OpcoesConfirmacao {
  titulo: string;
  texto: string;
  rotuloConfirmar?: string;
  rotuloCancelar?: string;
  perigo?: boolean;
}

interface PedidoConfirmacao extends OpcoesConfirmacao {
  resolver: (confirmado: boolean) => void;
}

type EnfileirarConfirmacao = (opcoes: OpcoesConfirmacao) => Promise<boolean>;

let despachanteGlobal: EnfileirarConfirmacao | null = null;

const ContextoConfirmacao = createContext<EnfileirarConfirmacao | null>(null);

/** Pede confirmação ao usuário pelo provedor montado na casca; devolve `false` se não houver provedor. */
export function confirmar(opcoes: OpcoesConfirmacao): Promise<boolean> {
  if (despachanteGlobal === null) return Promise.resolve(false);
  return despachanteGlobal(opcoes);
}

/** Hook opcional para disparar confirmações a partir de componentes dentro de `ProvedorConfirmacao`. */
export function useConfirmar(): EnfileirarConfirmacao {
  return useContext(ContextoConfirmacao) ?? confirmar;
}

/** Provedor único que gerencia a fila de confirmações e renderiza `ModalConfirmacao`. */
export function ProvedorConfirmacao({ children }: { children: ReactNode }) {
  const [fila, setFila] = useState<PedidoConfirmacao[]>([]);
  const filaRef = useRef(fila);
  filaRef.current = fila;

  const enfileirar = useCallback<EnfileirarConfirmacao>((opcoes) => {
    return new Promise<boolean>((resolver) => {
      setFila((atual) => [...atual, { ...opcoes, resolver }]);
    });
  }, []);

  useEffect(() => {
    despachanteGlobal = enfileirar;
    return () => {
      if (despachanteGlobal === enfileirar) despachanteGlobal = null;
      for (const pendente of filaRef.current) pendente.resolver(false);
    };
  }, [enfileirar]);

  const atual = fila[0] ?? null;

  function responder(confirmado: boolean) {
    setFila((lista) => {
      const [primeiro, ...resto] = lista;
      if (primeiro) primeiro.resolver(confirmado);
      return resto;
    });
  }

  return (
    <ContextoConfirmacao.Provider value={enfileirar}>
      {children}
      {atual !== null && (
        <ModalConfirmacao
          titulo={atual.titulo}
          texto={atual.texto}
          rotuloConfirmar={atual.rotuloConfirmar}
          rotuloCancelar={atual.rotuloCancelar}
          perigo={atual.perigo}
          aoConfirmar={() => responder(true)}
          aoCancelar={() => responder(false)}
        />
      )}
    </ContextoConfirmacao.Provider>
  );
}
