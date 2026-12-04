import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Check, ChevronDown } from "lucide-react";

export interface OpcaoMenu<T extends string> {
  id: T;
  rotulo: string;
  descricao?: string;
  /** Opção que não dá para escolher agora; `motivo` diz por quê. */
  desabilitada?: boolean;
  motivo?: string | null;
  icone?: ReactNode;
}

/**
 * Controle compacto do compositor (escopo e motor): um botão com o valor atual que abre, para
 * cima, uma lista de opções com a explicação de cada uma. Teclado: Enter, Espaço e setas abrem;
 * setas, Home e End movem; Enter e Espaço escolhem; Esc fecha e devolve o foco ao botão (sem fechar
 * o chat); Tab fecha.
 */
export function MenuSeletor<T extends string>({
  rotuloAcessivel,
  valor,
  opcoes,
  aoMudar,
  desabilitado,
  icone,
  textoBotao,
  dica,
}: {
  rotuloAcessivel: string;
  valor: T;
  opcoes: readonly OpcaoMenu<T>[];
  aoMudar: (id: T) => void;
  desabilitado?: boolean;
  icone: ReactNode;
  textoBotao: string;
  /** Explicação do valor atual, no tooltip do botão. */
  dica?: string;
}) {
  const [aberto, setAberto] = useState(false);
  const [ativa, setAtiva] = useState(0);
  const raiz = useRef<HTMLDivElement>(null);
  const botao = useRef<HTMLButtonElement>(null);
  const itens = useRef<(HTMLDivElement | null)[]>([]);
  const idLista = useId();
  const idDica = useId();

  function abrir() {
    const i = Math.max(
      0,
      opcoes.findIndex((o) => o.id === valor),
    );
    setAtiva(i);
    setAberto(true);
  }

  function fechar(devolverFoco: boolean) {
    setAberto(false);
    if (devolverFoco) botao.current?.focus();
  }

  function escolher(o: OpcaoMenu<T>) {
    if (o.desabilitada) return;
    aoMudar(o.id);
    fechar(true);
  }

  // Com a lista aberta, o foco vai para a opção ativa.
  useEffect(() => {
    if (aberto) itens.current[ativa]?.focus({ preventScroll: true });
  }, [aberto, ativa]);

  // Clique fora fecha.
  useEffect(() => {
    if (!aberto) return;
    function aoClicarFora(e: MouseEvent) {
      if (raiz.current !== null && !raiz.current.contains(e.target as Node)) setAberto(false);
    }
    document.addEventListener("mousedown", aoClicarFora);
    return () => document.removeEventListener("mousedown", aoClicarFora);
  }, [aberto]);

  function proxima(de: number, passo: 1 | -1): number {
    for (let k = 1; k <= opcoes.length; k += 1) {
      const i = (de + passo * k + opcoes.length * k) % opcoes.length;
      if (opcoes[i]?.desabilitada !== true) return i;
    }
    return de;
  }

  function aoTeclar(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key === "Escape" && aberto) {
      // Fecha só o menu: o chat por trás ignora o Esc já tratado.
      e.preventDefault();
      e.stopPropagation();
      fechar(true);
      return;
    }
    if (!aberto) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setAtiva((a) => proxima(a, 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setAtiva((a) => proxima(a, -1));
    } else if (e.key === "Home") {
      e.preventDefault();
      setAtiva(proxima(-1, 1));
    } else if (e.key === "End") {
      e.preventDefault();
      setAtiva(proxima(opcoes.length, -1));
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      const o = opcoes[ativa];
      if (o !== undefined) escolher(o);
    } else if (e.key === "Tab") {
      setAberto(false);
    }
  }

  function aoTeclarBotao(e: KeyboardEvent<HTMLButtonElement>) {
    if (!aberto && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      abrir();
    }
  }

  return (
    <div className="busca-menu" ref={raiz} onKeyDown={aoTeclar}>
      <button
        ref={botao}
        type="button"
        className="busca-menu-botao"
        aria-haspopup="listbox"
        aria-expanded={aberto}
        aria-controls={aberto ? idLista : undefined}
        aria-label={`${rotuloAcessivel}: ${textoBotao}`}
        aria-describedby={dica ? idDica : undefined}
        title={dica ? `${textoBotao}. ${dica}` : textoBotao}
        disabled={desabilitado}
        onClick={() => (aberto ? fechar(false) : abrir())}
        onKeyDown={aoTeclarBotao}
      >
        {icone}
        <span className="busca-menu-texto">{textoBotao}</span>
        <ChevronDown className="icone-sm busca-menu-seta" aria-hidden />
      </button>
      {dica && (
        <span className="so-leitor" id={idDica}>
          {dica}
        </span>
      )}
      {aberto && (
        <div className="busca-menu-lista" id={idLista} role="listbox" aria-label={rotuloAcessivel}>
          {opcoes.map((o, i) => {
            const marcada = o.id === valor;
            return (
              <div
                key={o.id}
                ref={(el) => {
                  itens.current[i] = el;
                }}
                role="option"
                aria-selected={marcada}
                aria-disabled={o.desabilitada ? true : undefined}
                tabIndex={i === ativa ? 0 : -1}
                className={`busca-menu-opcao${marcada ? " is-marcada" : ""}${o.desabilitada ? " is-desabilitada" : ""}`}
                onClick={() => escolher(o)}
                onMouseMove={() => i !== ativa && !o.desabilitada && setAtiva(i)}
              >
                <span className="busca-menu-opcao-icone">{o.icone}</span>
                <span className="busca-menu-opcao-corpo">
                  <span className="busca-menu-opcao-rotulo">{o.rotulo}</span>
                  {(o.motivo || o.descricao) && <span className="busca-menu-opcao-descricao">{o.motivo ?? o.descricao}</span>}
                </span>
                {marcada && <Check className="icone-sm busca-menu-opcao-marca" aria-hidden />}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
