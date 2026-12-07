import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { criarArmazem, useArmazem } from "../estado/armazem";
import { mensagemDeErro } from "../transporte/ipc";
import { avisar } from "../telas/comum/avisos";
import {
  ditadoEstado,
  ditadoHandy,
  ditadoSistema,
  EVENTO_DITADO_MUDOU,
  type EstadoDitado,
} from "./apiDitado";
import { usePacotesInstalados } from "../casca/pacotesInstalados";
import "../estilos/ditado.css";

/** Modo de ditado ativo: Handy (IA local) ou ditado padrão do Windows (Win+H). */
export type ModoDitado = "handy" | "sistema";

/** Seletor do campo editável dentro de uma seção (textarea, input de texto ou editor CodeMirror). */
const SELETOR_CAMPO =
  'textarea:not([disabled]):not([readonly]), input:not([type]):not([disabled]):not([readonly]), input[type="text"]:not([disabled]):not([readonly]), input[type="search"]:not([disabled]):not([readonly]), .cm-content[contenteditable="true"], [contenteditable="true"]';

/** Modo usado: com o Handy no computador, transcrição por IA; sem ele, o ditado padrão do Windows. */
export function modoDoDitado(estado: EstadoDitado | null): ModoDitado | null {
  if (!estado || !estado.botoes_visiveis) return null;
  if (estado.handy_encontrado != null) return "handy";
  return estado.sistema_disponivel ? "sistema" : null;
}

function alternarModo(modo: ModoDitado): Promise<void> {
  return modo === "handy" ? ditadoHandy("alternar") : ditadoSistema();
}

function cancelarModo(modo: ModoDitado): Promise<void> {
  return modo === "handy" ? ditadoHandy("cancelar") : ditadoSistema();
}

// Estado compartilhado por todos os botões da tela (uma só consulta ao backend e escuta limpa por contagem).
const armazemDitado = criarArmazem<EstadoDitado | null>(null, (definir) => {
  let ativo = true;
  let carregando: Promise<void> | null = null;

  function carregarEstado(): Promise<void> {
    carregando ??= ditadoEstado()
      .then((e) => {
        if (ativo) definir(() => e);
      })
      .catch(() => undefined)
      .finally(() => {
        carregando = null;
      });
    return carregando;
  }

  void carregarEstado();
  const aoMudar = () => void carregarEstado();
  if (typeof window !== "undefined") {
    window.addEventListener(EVENTO_DITADO_MUDOU, aoMudar);
  }
  return () => {
    ativo = false;
    if (typeof window !== "undefined") {
      window.removeEventListener(EVENTO_DITADO_MUDOU, aoMudar);
    }
  };
});

function useEstadoDitado(): EstadoDitado | null {
  return useArmazem(armazemDitado);
}

// Só um botão grava por vez: o que está gravando se registra aqui para ser parado por outro.
let gravandoAgora: { modo: ModoDitado; parar: () => void } | null = null;

interface Props {
  /** Devolve o campo que recebe o texto; sem ele, usa o primeiro campo de texto da seção. */
  alvo?: () => HTMLElement | null;
  className?: string;
  /** Ordem de foco; a barra de formatação usa -1 e navega pelas setas. */
  tabIndex?: number;
}

/**
 * Botão de microfone único do ditado por voz (AIE-67). Com o Handy instalado, transcreve com ele
 * (IA local); sem o Handy, usa o ditado padrão do Windows. O texto é colado no campo da seção
 * onde o botão está; o app só liga e desliga a gravação.
 */
export function BotaoDitado({ alvo, className, tabIndex }: Props) {
  const instalados = usePacotesInstalados();
  const estado = useEstadoDitado();
  const modo = modoDoDitado(estado);
  const [gravando, setGravando] = useState<ModoDitado | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  const gravandoRef = useRef<ModoDitado | null>(null);
  gravandoRef.current = gravando;

  const interromper = useCallback(async () => {
    const m = gravandoRef.current;
    if (!m) return;
    setGravando(null);
    if (gravandoAgora?.modo === m) gravandoAgora = null;
    try {
      await cancelarModo(m);
    } catch {
      // Melhor esforço: a pessoa para pelo próprio Handy ou Win+H.
    }
  }, []);

  // Esc cancela; sair da tela com a gravação ligada também.
  useEffect(() => {
    if (!gravando) return;
    const aoTeclar = (e: KeyboardEvent) => {
      if (e.key === "Escape") void interromper();
    };
    document.addEventListener("keydown", aoTeclar, true);
    return () => document.removeEventListener("keydown", aoTeclar, true);
  }, [gravando, interromper]);
  useEffect(
    () => () => {
      if (gravandoRef.current) void cancelarModo(gravandoRef.current).catch(() => undefined);
    },
    [],
  );

  if (!instalados.has("sticky-foco-ditado") || !modo) return null;

  const achar = (): HTMLElement | null => {
    if (alvo) return alvo();
    const secao = ref.current?.parentElement;
    return secao?.querySelector<HTMLElement>(SELETOR_CAMPO) ?? null;
  };

  async function acionar() {
    if (ocupado || !modo) return;
    setOcupado(true);
    try {
      if (gravando) {
        setGravando(null);
        gravandoAgora = null;
        await alternarModo(gravando);
        return;
      }
      if (gravandoAgora) {
        gravandoAgora.parar();
        await new Promise((r) => window.setTimeout(r, 150));
      }
      // O texto entra onde está o foco: garante que seja o campo desta seção.
      achar()?.focus();
      await alternarModo(modo);
      setGravando(modo);
      gravandoAgora = {
        modo,
        parar: () => {
          setGravando(null);
          void cancelarModo(modo).catch(() => undefined);
        },
      };
    } catch (e: unknown) {
      setGravando(null);
      avisar(mensagemDeErro(e), { tipo: "erro", duracaoMs: 8000 });
    } finally {
      setOcupado(false);
    }
  }

  const titulo = gravando
    ? "Parar o ditado (Esc cancela)"
    : modo === "handy"
      ? "Ditar com o Handy (transcrição por IA local)"
      : "Ditar com o ditado padrão do Windows (Win+H)";

  return (
    <button
      ref={ref}
      type="button"
      className={`ditado-microfone${gravando ? " is-gravando" : ""}${className ? ` ${className}` : ""}`}
      aria-pressed={gravando !== null}
      aria-label={titulo}
      title={titulo}
      disabled={ocupado}
      tabIndex={tabIndex}
      // Não tira o foco do campo: é nele que o texto vai entrar.
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => void acionar()}
    >
      {gravando ? <OndasGravacao /> : <IconeMicrofone />}
    </button>
  );
}

/** Microfone de cápsula com haste: traço arredondado, no mesmo peso dos ícones Lucide do app. */
function IconeMicrofone() {
  return (
    <svg
      className="ditado-icone ditado-icone-mic"
      viewBox="0 0 24 24"
      width="16"
      height="16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <rect className="ditado-mic-capsula" x="9" y="2.5" width="6" height="11.5" rx="3" />
      <path className="ditado-mic-haste" d="M5.5 11.5a6.5 6.5 0 0 0 13 0" />
      <path className="ditado-mic-haste" d="M12 18v3.5M8.5 21.5h7" />
    </svg>
  );
}

/** Quatro barras que sobem e descem enquanto grava; clicar para parar. */
function OndasGravacao() {
  return (
    <span className="ditado-icone ditado-ondas" aria-hidden>
      <span />
      <span />
      <span />
      <span />
    </span>
  );
}

/** Envolve um campo de texto e põe o microfone no canto superior direito da seção. */
export function ComDitado({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <div className={`ditado-wrap${className ? ` ${className}` : ""}`}>
      {children}
      <BotaoDitado className="ditado-microfone-canto" />
    </div>
  );
}
