// Widget de Foco flutuante (tela widget-foco v2 do artefato): card normal ou modo bolinha, uma
// pílula de 172x48 px com mini anel de progresso, o tempo e a tarefa (`PilulaFoco.tsx`). A janela do
// Tauri é redimensionada pelos comandos do
// ADR 0016: `janela_flutuante_bolinha` (reduzir/expandir, guarda o estado) e
// `janela_flutuante_tamanho` (o card cresce a partir da bolinha e a janela acompanha a altura do
// conteúdo), sempre com o canto superior direito fixo: o card abre para baixo.
import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { janelaFlutuanteBolinha, janelaFlutuanteTamanho } from "../telas/sticky-notes/apiSticky";
import { useFoco } from "../telas/sticky-notes/estadoFoco";
import { CardFoco, type MedidaCard, type PropsCardFoco } from "./CardFoco";
import { iniciarArraste } from "./arrasteBolinha";
import { ConteudoPilula, classesPilula, useVisaoPilula } from "./PilulaFoco";
import { criarControleBolinha } from "./controleBolinha";
import {
  LARGURA_CARD,
  SAIDA_CARD_MS,
  tamanhoComCardAberto,
  tamanhoSoBolinha,
} from "./geometriaFoco";
import { textoDeErro, useEstadoJanela, useSalvarAntesDeSair } from "./usarJanela";
import { acaoDoAtalho, decidirAlternar, passouDoLimiarArraste } from "./widgetLogica";

function movimentoReduzido(): boolean {
  try {
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  } catch {
    return false;
  }
}

type PropsComuns = Omit<PropsCardFoco, "modo" | "aoMedir" | "cardFixado" | "aoFixarCard">;

/** Modo bolinha: a pílula e, abaixo dela, o card que abre ao passar o mouse. */
function ModoBolinha({ comuns }: { comuns: PropsComuns }) {
  const { rotulo, uso } = comuns;
  const [aberto, setAberto] = useState(false);
  // Mouse sobre a bolinha: a pílula se expande para a esquerda (o card abre depois, no atraso do controle).
  const [sobre, setSobre] = useState(false);
  const [fixado, setFixado] = useState(false);
  const [controle] = useState(() => criarControleBolinha({ aoMudar: setAberto }));
  const [alturaCard, setAlturaCard] = useState<number | null>(null);
  const botao = useRef<HTMLButtonElement>(null);
  const arraste = useRef<{ x: number; y: number; arrastou: boolean } | null>(null);
  // O botão esquerdo continua apertado? (o arraste só começa depois de a janela voltar ao tamanho da bolinha)
  const apertado = useRef(false);
  const visao = useVisaoPilula(uso);

  useEffect(() => () => controle.destruir(), [controle]);

  useEffect(() => {
    function soltou() {
      apertado.current = false;
    }
    window.addEventListener("pointerup", soltou, true);
    return () => {
      window.removeEventListener("pointerup", soltou, true);
    };
  }, []);

  // A janela acompanha o card: cresce para baixo e para a esquerda ao abrir e encolhe depois da saída.
  useEffect(() => {
    if (aberto) {
      if (alturaCard === null) return;
      const t = tamanhoComCardAberto(alturaCard);
      void janelaFlutuanteTamanho(rotulo, t.largura, t.altura).catch(() => undefined);
      return;
    }
    const id = setTimeout(
      () => {
        const t = tamanhoSoBolinha();
        void janelaFlutuanteTamanho(rotulo, t.largura, t.altura).catch(() => undefined);
      },
      movimentoReduzido() ? 0 : SAIDA_CARD_MS,
    );
    return () => clearTimeout(id);
  }, [aberto, alturaCard, rotulo]);

  const aoMedir = useCallback((m: MedidaCard) => setAlturaCard((atual) => (atual === m.altura ? atual : m.altura)), []);

  function fixarCard() {
    const novo = !fixado;
    setFixado(novo);
    controle.fixar(novo);
  }

  function aoTeclar(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== "Escape" || !aberto) return;
    e.stopPropagation();
    setFixado(false);
    controle.fecharAgora();
    botao.current?.focus();
  }

  // Apertar e mover a bolinha arrasta a janela; apertar e soltar no lugar é um clique (abre o card).
  function aoApertar(e: PointerEvent<HTMLButtonElement>) {
    if (e.button !== 0) return;
    arraste.current = { x: e.clientX, y: e.clientY, arrastou: false };
    apertado.current = true;
  }
  function aoMover(e: PointerEvent<HTMLButtonElement>) {
    const a = arraste.current;
    if (a === null || a.arrastou || (e.buttons & 1) === 0) return;
    if (!passouDoLimiarArraste(a, { x: e.clientX, y: e.clientY })) return;
    a.arrastou = true;
    controle.fecharAgora();
    setFixado(false);
    // Com o card aberto a janela é grande: volta ao tamanho da bolinha (pílula parada) e só então arrasta.
    const t = tamanhoSoBolinha();
    void iniciarArraste({
      reduzir: () => janelaFlutuanteTamanho(rotulo, t.largura, t.altura),
      arrastar: () => getCurrentWindow().startDragging(),
      aindaApertado: () => apertado.current,
    });
  }
  function aoClicar() {
    const a = arraste.current;
    arraste.current = null;
    if (a?.arrastou) return;
    controle.abrirAgora();
  }

  return (
    <div className="fl-raiz fl-raiz-bolinha">
      <div
        className={`wf-pilula-wrap${sobre || aberto ? " wf-expandida" : ""}`}
        onPointerEnter={() => {
          setSobre(true);
          controle.entrar();
        }}
        onPointerLeave={() => {
          setSobre(false);
          controle.sair();
        }}
        onFocus={(e) => {
          if (e.target.matches(":focus-visible")) controle.abrirAgora();
        }}
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) controle.sair();
        }}
        onKeyDown={aoTeclar}
      >
        <button
          ref={botao}
          type="button"
          className={classesPilula(visao)}
          aria-haspopup="dialog"
          aria-expanded={aberto}
          aria-label={visao.rotulo}
          title={visao.dica}
          onPointerDown={aoApertar}
          onPointerMove={aoMover}
          onClick={aoClicar}
        >
          <ConteudoPilula visao={visao} />
        </button>
        <div className={`wf-card${aberto ? " wf-card-aberto" : ""}`} inert={!aberto}>
          <CardFoco
            {...comuns}
            modo="bolinha"
            cardFixado={fixado}
            aoFixarCard={fixarCard}
            aoTrocarModo={() => {
              controle.fecharAgora();
              setFixado(false);
              comuns.aoTrocarModo();
            }}
            aoMedir={aoMedir}
          />
        </div>
      </div>
    </div>
  );
}

/** Modo normal: o card ocupa a janela, que acompanha a altura do conteúdo (largura fixa de 320 px). */
function ModoCard({ comuns, trocando }: { comuns: PropsComuns; trocando: boolean }) {
  const { rotulo, uso } = comuns;
  const ultima = useRef<number | null>(null);
  // Enquanto a fila carrega, o card é só "Carregando…": não encolhe a janela por isso.
  const carregando = uso.foco === null && uso.erro === null;
  const carregandoRef = useRef(carregando);
  useEffect(() => {
    carregandoRef.current = carregando;
  });
  const aoMedir = useCallback(
    (m: MedidaCard) => {
      if (carregandoRef.current || ultima.current === m.altura) return;
      ultima.current = m.altura;
      void janelaFlutuanteTamanho(rotulo, LARGURA_CARD, m.altura).catch(() => undefined);
    },
    [rotulo],
  );
  return (
    <div className={`fl-raiz${trocando ? " fl-trocando" : ""}`}>
      <CardFoco {...comuns} modo="card" aoMedir={aoMedir} />
    </div>
  );
}

export function JanelaFoco({ rotulo }: { rotulo: string }) {
  const uso = useFoco();
  const { estado, carregada } = useEstadoJanela(rotulo);
  const [filaAberta, setFilaAberta] = useState(false);
  const [erroJanela, setErroJanela] = useState<string | null>(null);
  const [trocando, setTrocando] = useState(false);
  const bolinha = estado?.bolinha === true;

  useSalvarAntesDeSair();

  const trocarModo = useCallback(
    async (paraBolinha: boolean) => {
      // Esconde o conteúdo enquanto a janela muda de tamanho, para não piscar o card cortado.
      setTrocando(true);
      try {
        await janelaFlutuanteBolinha(rotulo, paraBolinha);
        setErroJanela(null);
      } catch (e) {
        setErroJanela(textoDeErro(paraBolinha ? "Não consegui reduzir a bolinha." : "Não consegui voltar ao tamanho normal.", e));
      } finally {
        setTimeout(() => setTrocando(false), 120);
      }
    },
    [rotulo],
  );

  // Atalhos: Espaço, Ctrl+Enter, Ctrl+R, Ctrl+5, Ctrl+1, Ctrl+L e Ctrl+Shift+F (Esc é de cada parte).
  const agoraRef = useRef({ uso, bolinha, trocarModo });
  useEffect(() => {
    agoraRef.current = { uso, bolinha, trocarModo };
  });
  useEffect(() => {
    function aoTeclar(e: globalThis.KeyboardEvent) {
      const alvo = e.target instanceof Element ? e.target : null;
      const emControle =
        alvo !== null &&
        alvo.closest("input, textarea, select, button, summary, [contenteditable='true'], [role='button']") !== null;
      const acao = acaoDoAtalho(e, emControle);
      if (acao === null || acao === "esc") return;
      const { uso: atual, bolinha: emBolinha, trocarModo: trocar } = agoraRef.current;
      const tarefa = atual.agora.tarefa;
      e.preventDefault();
      switch (acao) {
        case "bolinha":
          void trocar(!emBolinha);
          break;
        case "fila":
          setFilaAberta((a) => !a);
          break;
        case "alternar": {
          const decisao = decidirAlternar(atual.agora.situacao);
          if (decisao !== null) void atual.acoes.timer(decisao);
          break;
        }
        case "concluir":
          if (tarefa !== null) void atual.acoes.concluir(tarefa.titulo);
          break;
        case "reiniciar":
          if (atual.agora.situacao === "rodando" || atual.agora.situacao === "pausado") void atual.acoes.timer("reiniciar");
          break;
        case "mais5":
          if (tarefa !== null) void atual.acoes.timer("estender", 5);
          break;
        case "mais15":
          if (tarefa !== null) void atual.acoes.timer("estender", 15);
          break;
      }
    }
    window.addEventListener("keydown", aoTeclar);
    return () => window.removeEventListener("keydown", aoTeclar);
  }, []);

  if (!carregada) return null;

  const comuns: PropsComuns = {
    rotulo,
    uso,
    estado,
    filaAberta,
    aoAlternarFila: () => setFilaAberta((a) => !a),
    aoTrocarModo: () => void trocarModo(!bolinha),
    erroJanela,
    aoErroJanela: setErroJanela,
  };

  return bolinha ? <ModoBolinha comuns={comuns} /> : <ModoCard comuns={comuns} trocando={trocando} />;
}
