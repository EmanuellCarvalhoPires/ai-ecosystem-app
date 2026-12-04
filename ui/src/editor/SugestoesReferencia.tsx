// Menu de referências do Environment Keys (AIE-53) para campos simples (<textarea> e <input>):
// descrição e comentários do card do Kanban e valores do painel de propriedades. Usa o mesmo
// núcleo do editor de notas, então os níveis, as opções e o texto inserido são idênticos.
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import {
  Eye,
  Funnel,
  IdCard,
  KeyRound,
  Layers,
  Lock,
  ShieldCheck,
  UserRoundKey,
  Variable,
  type LucideIcon,
} from "lucide-react";
import {
  apiPlaceholdersReal,
  contextoDoPlaceholder,
  criarLeitorPlaceholders,
  mensagemSemOpcoes,
  sugerirOpcoesPlaceholder,
  textoDeAplicacaoPlaceholder,
  type ApiPlaceholders,
  type ContextoPlaceholder,
  type IconePlaceholder,
  type OpcaoPlaceholder,
} from "./placeholdersNucleo";

const ICONES: Record<IconePlaceholder, LucideIcon> = {
  "key-round": KeyRound,
  "user-round-key": UserRoundKey,
  "shield-check": ShieldCheck,
  variable: Variable,
  layers: Layers,
  lock: Lock,
  "id-card": IdCard,
  eye: Eye,
  funnel: Funnel,
};

/** Teclas que só movem o cursor: o menu é recalculado para a nova posição. */
const TECLAS_DE_CURSOR = new Set(["ArrowLeft", "ArrowRight", "Home", "End"]);

const SEM_DADOS = { segredos: [], valores: [], agrupamentos: [] };

type Campo = HTMLTextAreaElement | HTMLInputElement;

/** Contexto do cursor num campo simples: só a linha atual conta, como no editor de notas. */
export function contextoNoCampo(
  texto: string,
  cursor: number,
): { ctx: ContextoPlaceholder; inicioLinha: number } | null {
  const inicioLinha = texto.lastIndexOf("\n", cursor - 1) + 1;
  const ctx = contextoDoPlaceholder(texto.slice(inicioLinha, cursor));
  return ctx ? { ctx, inicioLinha } : null;
}

/** Aplica uma opção ao texto do campo: devolve o texto novo, o cursor e se o menu reabre. */
export function aplicarNoCampo(
  texto: string,
  cursor: number,
  achado: { ctx: ContextoPlaceholder; inicioLinha: number },
  valor: string,
): { texto: string; cursor: number; reabrir: boolean } {
  const de = achado.inicioLinha + achado.ctx.inicioSubstituicao;
  const fimLinha = texto.indexOf("\n", cursor);
  const depois = texto.slice(cursor, fimLinha < 0 ? texto.length : fimLinha);
  const { inserir, deslocamento, reabrir } = textoDeAplicacaoPlaceholder(
    achado.ctx.modo,
    valor,
    depois,
  );
  return {
    texto: texto.slice(0, de) + inserir + texto.slice(cursor),
    cursor: de + deslocamento,
    reabrir,
  };
}

const PROPRIEDADES_ESPELHO = [
  "boxSizing",
  "width",
  "borderTopWidth",
  "borderRightWidth",
  "borderBottomWidth",
  "borderLeftWidth",
  "paddingTop",
  "paddingRight",
  "paddingBottom",
  "paddingLeft",
  "fontFamily",
  "fontSize",
  "fontWeight",
  "fontStyle",
  "letterSpacing",
  "lineHeight",
  "textTransform",
  "wordSpacing",
  "tabSize",
] as const;

/** Posição na tela (fixa) logo abaixo do cursor do campo, medida por um espelho invisível. */
function posicaoDoCursor(
  campo: Campo,
  cursor: number,
): { x: number; y: number } {
  const doc = campo.ownerDocument;
  const estilo = doc.defaultView?.getComputedStyle(campo);
  const caixa = campo.getBoundingClientRect();
  if (!estilo) return { x: caixa.left, y: caixa.bottom };
  const espelho = doc.createElement("div");
  for (const p of PROPRIEDADES_ESPELHO) espelho.style[p] = estilo[p];
  espelho.style.position = "absolute";
  espelho.style.visibility = "hidden";
  espelho.style.top = "0";
  espelho.style.left = "-9999px";
  espelho.style.whiteSpace =
    campo instanceof HTMLTextAreaElement ? "pre-wrap" : "pre";
  espelho.style.overflowWrap = "break-word";
  espelho.textContent = campo.value.slice(0, cursor);
  const marca = doc.createElement("span");
  marca.textContent = "​";
  espelho.appendChild(marca);
  doc.body.appendChild(espelho);
  const alturaLinha = marca.offsetHeight || parseFloat(estilo.fontSize) * 1.4;
  const x = caixa.left + marca.offsetLeft - campo.scrollLeft;
  const y = caixa.top + marca.offsetTop - campo.scrollTop + alturaLinha;
  espelho.remove();
  return {
    x: Math.min(Math.max(x, caixa.left), caixa.right),
    y: Math.min(Math.max(y, caixa.top), caixa.bottom + 4),
  };
}

interface EstadoMenu {
  ctx: ContextoPlaceholder;
  inicioLinha: number;
  opcoes: OpcaoPlaceholder[];
  mensagem: string | null;
  x: number;
  y: number;
}

/**
 * Liga o menu de referências a um campo controlado. Encadeie `aoTeclar` no onKeyDown do campo
 * (se devolver true, o evento já foi tratado) e renderize `menu` em qualquer lugar.
 */
export function useSugestoesReferencia({
  campoRef,
  valor,
  aoMudar,
  desabilitado = false,
  api = apiPlaceholdersReal,
}: {
  campoRef: RefObject<Campo | null>;
  valor: string;
  aoMudar: (texto: string) => void;
  desabilitado?: boolean;
  api?: ApiPlaceholders;
}): { aoTeclar: (e: KeyboardEvent<Campo>) => boolean; menu: ReactNode } {
  const leitor = useMemo(() => criarLeitorPlaceholders(api, 5000), [api]);
  const [menu, setMenu] = useState<EstadoMenu | null>(null);
  const [destaque, setDestaque] = useState(0);
  const cursorPendente = useRef<number | null>(null);
  const consulta = useRef(0);
  const idLista = useId();

  const fechar = useCallback(() => {
    consulta.current += 1;
    setMenu(null);
  }, []);

  const atualizar = useCallback(async () => {
    const campo = campoRef.current;
    if (!campo || desabilitado || campo.ownerDocument.activeElement !== campo)
      return fechar();
    const cursor = campo.selectionStart ?? campo.value.length;
    if (cursor !== (campo.selectionEnd ?? cursor)) return fechar();
    const achado = contextoNoCampo(campo.value, cursor);
    if (!achado) return fechar();
    const minha = ++consulta.current;
    const dados = achado.ctx.modo === "tipo" ? SEM_DADOS : await leitor.obter();
    if (minha !== consulta.current || campoRef.current !== campo) return;
    const opcoes = dados ? sugerirOpcoesPlaceholder(achado.ctx, dados) : [];
    const mensagem =
      opcoes.length === 0 ? mensagemSemOpcoes(achado.ctx, dados) : null;
    if (opcoes.length === 0 && mensagem === null) return fechar();
    const { x, y } = posicaoDoCursor(campo, cursor);
    setDestaque(0);
    setMenu({ ...achado, opcoes, mensagem, x, y });
  }, [campoRef, desabilitado, fechar, leitor]);

  // Depois de cada mudança do texto: põe o cursor onde a aplicação pediu e recalcula o menu.
  useLayoutEffect(() => {
    const campo = campoRef.current;
    if (campo && cursorPendente.current !== null) {
      campo.setSelectionRange(cursorPendente.current, cursorPendente.current);
      cursorPendente.current = null;
    }
    void atualizar();
  }, [valor, atualizar, campoRef]);

  // Fecha ao sair do campo ou ao redimensionar a janela; recalcula ao clicar ou mover o cursor.
  // Sem lista de dependências: o campo pode nascer depois (descrição em modo de edição) ou ser
  // trocado, e os ouvintes acompanham o elemento atual a cada renderização.
  useEffect(() => {
    const campo = campoRef.current;
    if (!campo) return;
    const aoSair = () => fechar();
    const aoClicar = () => void atualizar();
    const aoSoltarTecla = (e: Event) => {
      if (TECLAS_DE_CURSOR.has((e as globalThis.KeyboardEvent).key))
        void atualizar();
    };
    campo.addEventListener("blur", aoSair);
    campo.addEventListener("click", aoClicar);
    campo.addEventListener("keyup", aoSoltarTecla);
    window.addEventListener("resize", aoSair);
    return () => {
      campo.removeEventListener("blur", aoSair);
      campo.removeEventListener("click", aoClicar);
      campo.removeEventListener("keyup", aoSoltarTecla);
      window.removeEventListener("resize", aoSair);
    };
  });

  const aplicar = useCallback(
    (opcao: OpcaoPlaceholder) => {
      const campo = campoRef.current;
      if (!campo || !menu) return;
      const cursor = campo.selectionStart ?? campo.value.length;
      const achado = contextoNoCampo(campo.value, cursor);
      if (!achado) return fechar();
      const novo = aplicarNoCampo(campo.value, cursor, achado, opcao.rotulo);
      cursorPendente.current = novo.cursor;
      if (!novo.reabrir) fechar();
      aoMudar(novo.texto);
    },
    [aoMudar, campoRef, fechar, menu],
  );

  const aoTeclar = useCallback(
    (e: KeyboardEvent<Campo>): boolean => {
      if (!menu) return false;
      const total = menu.opcoes.length;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        fechar();
        return true;
      }
      if (total === 0) return false;
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        setDestaque((d) =>
          e.key === "ArrowDown" ? (d + 1) % total : (d - 1 + total) % total,
        );
        return true;
      }
      if (
        (e.key === "Enter" || e.key === "Tab") &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.shiftKey
      ) {
        e.preventDefault();
        e.stopPropagation();
        aplicar(menu.opcoes[Math.min(destaque, total - 1)]);
        return true;
      }
      return false;
    },
    [aplicar, destaque, fechar, menu],
  );

  const ativo =
    menu && menu.opcoes.length > 0
      ? `${idLista}-${Math.min(destaque, menu.opcoes.length - 1)}`
      : undefined;
  useEffect(() => {
    const campo = campoRef.current;
    if (!campo) return;
    if (ativo) campo.setAttribute("aria-activedescendant", ativo);
    else campo.removeAttribute("aria-activedescendant");
  }, [ativo, campoRef]);

  const elemento =
    menu === null
      ? null
      : createPortal(
          <div
            className="aie-ref-menu"
            style={{ left: menu.x, top: menu.y }}
            // Clicar no menu não tira o foco do campo.
            onMouseDown={(e) => e.preventDefault()}
          >
            {menu.opcoes.length === 0 ? (
              <p className="aie-ref-menu-vazio">{menu.mensagem}</p>
            ) : (
              <ul
                id={idLista}
                role="listbox"
                aria-label="Referências do Environment Keys"
              >
                {menu.opcoes.map((o, i) => {
                  const Icone = ICONES[o.icone];
                  const selecionada =
                    i === Math.min(destaque, menu.opcoes.length - 1);
                  return (
                    <li
                      key={`${o.rotulo}-${i}`}
                      id={`${idLista}-${i}`}
                      role="option"
                      aria-selected={selecionada}
                      className="aie-ref-opcao"
                      title={o.info || undefined}
                      ref={
                        selecionada
                          ? (el) => el?.scrollIntoView({ block: "nearest" })
                          : undefined
                      }
                      onMouseEnter={() => setDestaque(i)}
                      onClick={() => aplicar(o)}
                    >
                      <Icone
                        className="lucide aie-ref-icone"
                        strokeWidth={1.75}
                        aria-hidden
                      />
                      <span className="aie-ref-rotulo">
                        {o.titulo ?? o.rotulo}
                      </span>
                      <span className="aie-ref-detalhe">{o.detalhe}</span>
                    </li>
                  );
                })}
              </ul>
            )}
            {menu.opcoes.length > 0 && (
              <p className="aie-ref-menu-rodape">
                {menu.ctx.modo === "tipo" || menu.ctx.modo === "grupo"
                  ? "Enter para seguir"
                  : "Enter para inserir"}{" "}
                · Esc para fechar
              </p>
            )}
          </div>,
          document.body,
        );

  return { aoTeclar, menu: elemento };
}
