// Card do widget de Foco (telas widget-foco v2 e widget-fila do artefato): barra de arraste com os
// botões, tarefa atual, timer, controles, próxima tarefa e, com a fila aberta, a lista completa.
// Serve para o modo normal e para o card que abre sobre a bolinha (`modo="bolinha"`).
import { useEffect, useRef, useState, type RefObject } from "react";
import {
  CircleAlert,
  CircleCheck,
  Eye,
  EyeOff,
  List,
  Lock,
  LockOpen,
  Maximize2,
  Minimize2,
  Pause,
  Pin,
  PinOff,
  Play,
  RotateCcw,
  Target,
  Timer,
  Undo2,
  X,
  ChevronDown,
  ChevronUp,
} from "lucide-react";
import {
  janelaFlutuanteFechar,
  janelaFlutuanteFixar,
  janelaFlutuanteProteger,
  type EstadoJanela,
} from "../telas/sticky-notes/apiSticky";
import type { UsoFoco } from "../telas/sticky-notes/estadoFoco";
import { EtiquetaHorario } from "../telas/sticky-notes/EtiquetaHorario";
import { indiceDestacado } from "../telas/sticky-notes/focoLogica";
import { BotaoMini } from "./BotaoMini";
import { ConcluidasHoje, FilaWidget, FormularioRapido } from "./FilaWidget";
import { PopoverTimer } from "./PopoverTimer";
import { textoDeErro } from "./usarJanela";
import {
  controlesTimer,
  decidirTroca,
  proximaTarefa,
  textoConclusao,
  textosTimer,
  type TrocaTarefa,
} from "./widgetLogica";

const DICA_SEM_PROTECAO =
  "Indisponível neste Windows: a proteção precisa do Windows 10 versão 2004 ou mais novo";
/** Quanto tempo a tarefa concluída fica saindo, e o aviso com o tempo gasto, na tela. */
const TROCA_MS = 900;
const AVISO_CONCLUSAO_MS = 6000;

/** Medida do card, em px: a janela acompanha a altura (o popover de timer abre dentro do card). */
export interface MedidaCard {
  altura: number;
}

export interface PropsCardFoco {
  rotulo: string;
  uso: UsoFoco;
  estado: EstadoJanela | undefined;
  modo: "card" | "bolinha";
  filaAberta: boolean;
  aoAlternarFila: () => void;
  /** Reduzir a bolinha (modo card) ou Voltar ao tamanho normal (modo bolinha). */
  aoTrocarModo: () => void;
  /** "Fixar card aberto" (só no modo bolinha). */
  cardFixado?: boolean;
  aoFixarCard?: () => void;
  /** Aviso de erro vindo da janela (reduzir, fixar...); `aoErroJanela(null)` o dispensa. */
  erroJanela: string | null;
  aoErroJanela: (mensagem: string | null) => void;
  aoMedir: (medida: MedidaCard) => void;
}

/** Observa o tamanho do card e avisa a altura, com pequena espera. */
function useMedidaCard(ref: RefObject<HTMLElement | null>, aoMedir: (m: MedidaCard) => void) {
  const aoMedirRef = useRef(aoMedir);
  useEffect(() => {
    aoMedirRef.current = aoMedir;
  });
  useEffect(() => {
    const card = ref.current;
    if (card === null) return;
    let temporizador: ReturnType<typeof setTimeout> | undefined;
    function medir() {
      if (card === null) return;
      aoMedirRef.current({ altura: card.offsetHeight });
    }
    const observador = new ResizeObserver(() => {
      clearTimeout(temporizador);
      temporizador = setTimeout(medir, 30);
    });
    observador.observe(card);
    medir();
    return () => {
      observador.disconnect();
      clearTimeout(temporizador);
    };
  }, [ref]);
}

/** Troca de tarefa: a que saiu do topo aparece riscada e some; vale para concluir, pular e remover. */
function useTroca(titulo: string | null, ultimaConcluida: string | null): TrocaTarefa | null {
  const [troca, setTroca] = useState<TrocaTarefa | null>(null);
  const anterior = useRef<string | null>(null);
  useEffect(() => {
    const nova = decidirTroca(anterior.current, titulo, ultimaConcluida);
    anterior.current = titulo;
    if (nova === null) return;
    setTroca(nova);
    const id = setTimeout(() => setTroca(null), TROCA_MS);
    return () => clearTimeout(id);
  }, [titulo, ultimaConcluida]);
  return troca;
}

/** Aviso "Concluída em N min" quando uma tarefa entra nas concluídas (a primeira leitura não conta). */
function useAvisoConclusao(uso: UsoFoco): string | null {
  const [texto, setTexto] = useState<string | null>(null);
  const ultima = uso.foco?.fila.concluidas[0];
  const marca = ultima === undefined ? null : `${ultima.titulo}|${ultima.concluida_em}`;
  const visto = useRef<{ lido: boolean; marca: string | null }>({ lido: false, marca: null });
  const carregado = uso.foco !== null;
  const gasto = ultima?.gasto_min ?? null;
  useEffect(() => {
    if (!carregado) return;
    const anterior = visto.current;
    visto.current = { lido: true, marca };
    if (!anterior.lido || marca === null || marca === anterior.marca || gasto === null) return;
    setTexto(textoConclusao(gasto));
    const id = setTimeout(() => setTexto(null), AVISO_CONCLUSAO_MS);
    return () => clearTimeout(id);
  }, [carregado, marca, gasto]);
  return texto;
}

function Barra({ props }: { props: PropsCardFoco }) {
  const { rotulo, estado, modo, filaAberta, aoAlternarFila, aoTrocarModo, cardFixado, aoFixarCard, aoErroJanela } = props;
  const protecaoOk = estado?.protecao_suportada !== false;

  async function agir(falha: string, acao: () => Promise<unknown>) {
    try {
      await acao();
      aoErroJanela(null);
    } catch (e) {
      aoErroJanela(textoDeErro(falha, e));
    }
  }

  return (
    <div className="fl-barra" data-tauri-drag-region>
      <span className="fl-alca" data-tauri-drag-region>
        <Target className="icone-sm" strokeWidth={1.75} aria-hidden data-tauri-drag-region />
        <span data-tauri-drag-region>Foco</span>
      </span>
      <BotaoMini
        classe="fl-expandir"
        icone={List}
        rotulo={filaAberta ? "Recolher fila" : "Expandir fila"}
        titulo={`${filaAberta ? "Recolher" : "Expandir"} fila (Ctrl+L)`}
        expandido={filaAberta}
        aoClicar={aoAlternarFila}
        filhos={filaAberta ? <ChevronUp strokeWidth={1.75} aria-hidden /> : <ChevronDown strokeWidth={1.75} aria-hidden />}
      />
      {modo === "card" ? (
        <BotaoMini
          icone={Minimize2}
          rotulo="Reduzir a bolinha"
          titulo="Reduzir a bolinha · Ctrl+Shift+F"
          aoClicar={aoTrocarModo}
        />
      ) : (
        <>
          <BotaoMini
            icone={Maximize2}
            classe="wf-voltar"
            rotulo="Voltar ao tamanho normal"
            titulo="Voltar ao tamanho normal · Ctrl+Shift+F"
            aoClicar={aoTrocarModo}
          />
          <BotaoMini
            icone={cardFixado ? Lock : LockOpen}
            classe="wf-fixar"
            rotulo="Fixar card aberto"
            titulo="Fixar card aberto: ele não recolhe ao tirar o mouse (Esc recolhe)"
            pressionado={cardFixado ?? false}
            aoClicar={aoFixarCard}
          />
        </>
      )}
      <BotaoMini
        icone={estado?.fixada ? Pin : PinOff}
        rotulo="Fixar no topo"
        titulo={estado?.fixada ? "Fixar no topo: ligado" : "Fixar no topo: desligado"}
        pressionado={estado?.fixada ?? false}
        desabilitado={estado === undefined}
        aoClicar={() => void agir("Não consegui fixar a janela.", () => janelaFlutuanteFixar(rotulo, !(estado?.fixada ?? false)))}
      />
      <BotaoMini
        icone={estado?.protegida && protecaoOk ? EyeOff : Eye}
        rotulo={protecaoOk ? `Proteção de captura: ${estado?.protegida ? "ligada" : "desligada"}` : "Proteção de captura: indisponível neste Windows"}
        titulo={
          protecaoOk
            ? `Proteção de captura: ${estado?.protegida ? "ligada. Oculto ao compartilhar a tela" : "desligada"}`
            : DICA_SEM_PROTECAO
        }
        pressionado={protecaoOk ? (estado?.protegida ?? false) : undefined}
        desabilitado={estado === undefined || !protecaoOk}
        aoClicar={() =>
          void agir("Não consegui mudar a proteção de captura.", () => janelaFlutuanteProteger(rotulo, !(estado?.protegida ?? false)))
        }
      />
      <BotaoMini
        icone={X}
        classe="fechar"
        rotulo="Fechar o widget"
        titulo="Fechar o widget"
        aoClicar={() => void agir("Não consegui fechar a janela.", () => janelaFlutuanteFechar(rotulo))}
      />
    </div>
  );
}

function TarefaAtual({ uso, aoAbrirPopover, popoverAberto, aoFecharPopover }: {
  uso: UsoFoco;
  aoAbrirPopover: () => void;
  popoverAberto: boolean;
  aoFecharPopover: () => void;
}) {
  const { agora, acoes, foco } = uso;
  const tarefa = agora.tarefa;
  const textos = textosTimer(agora);
  const controles = controlesTimer(agora.situacao);
  const proxima = proximaTarefa(foco?.fila.pendentes ?? []);
  const destacada = indiceDestacado(foco?.fila.pendentes ?? [], uso.destaque) === 0;
  const troca = useTroca(tarefa?.titulo ?? null, foco?.fila.concluidas[0]?.titulo ?? null);
  if (tarefa === null) return null;

  const esgotado = agora.situacao === "esgotado";
  const semTimer = agora.situacao === "sem-timer";

  return (
    <div className="wf-corpo" role={esgotado ? "status" : undefined} aria-live={esgotado ? "polite" : undefined}>
      <div className="wf-troca">
        {troca !== null && (
          <div className="wf-tarefa wf-velha" aria-hidden="true">
            <span className="wf-check-area">
              <input type="checkbox" className="sn-check-tarefa" checked={troca.concluida} readOnly tabIndex={-1} />
            </span>
            <p className="wf-nome">{troca.titulo}</p>
          </div>
        )}
        <div className={`wf-tarefa${troca !== null ? " wf-nova" : ""}${destacada ? " sn-destaque-horario" : ""}`}>
          <label className="wf-check-area" title="Concluir a tarefa (Ctrl+Enter)">
            <input
              type="checkbox"
              className="sn-check-tarefa"
              checked={false}
              aria-label={`Concluir: ${tarefa.titulo}`}
              onChange={() => void acoes.concluir(tarefa.titulo)}
            />
          </label>
          <div className="wf-tarefa-texto">
            <p className="wf-nome" title={tarefa.titulo}>
              {tarefa.titulo}
            </p>
            <EtiquetaHorario horario={tarefa.horario} />
          </div>
        </div>
      </div>

      {semTimer ? (
        <div className="wf-timer">
          <span className="wf-sem-timer">Sem timer</span>
          <button
            type="button"
            className={`sn-botao wf-btn${popoverAberto ? " wf-btn-aberto" : ""}`}
            title="Definir timer"
            aria-haspopup="dialog"
            aria-expanded={popoverAberto}
            onClick={popoverAberto ? aoFecharPopover : aoAbrirPopover}
          >
            <Timer className="icone-sm" strokeWidth={1.75} aria-hidden />
            Definir timer
          </button>
        </div>
      ) : (
        textos !== null && (
          <div className="wf-timer">
            <span
              className="wf-tempo"
              role={esgotado ? undefined : "timer"}
              aria-label={textos.ariaTempo}
            >
              {textos.tempo}
            </span>
            <span className="wf-meta">
              {agora.situacao === "rodando" && (
                <span className="wf-estado">
                  <span className="wf-ponto" aria-hidden="true" />
                  <b>{textos.estado}</b>
                </span>
              )}
              {agora.situacao === "pausado" && (
                <span className="wf-selo-pausa">
                  <Pause className="icone-sm" strokeWidth={1.75} aria-hidden />
                  {textos.estado}
                </span>
              )}
              {agora.situacao === "parado" && <b>{textos.estado}</b>}
              {esgotado && (
                <span className="wf-alerta">
                  <CircleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
                  <b>{textos.estado}</b>
                </span>
              )}
              <span>{textos.detalhe}</span>
            </span>
          </div>
        )
      )}

      {semTimer && popoverAberto && (
        <PopoverTimer aoFechar={aoFecharPopover} aoDefinir={(minutos) => acoes.timer("definir", minutos)} />
      )}

      <div
        className={`wf-progresso${esgotado ? " esgotado" : ""}`}
        role="progressbar"
        aria-label={semTimer ? "Sem timer definido" : "Tempo gasto"}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={agora.percentual}
      >
        <span style={{ ["--p" as string]: `${agora.percentual}%` }} />
      </div>

      {controles !== null && (
        <div className="wf-controles">
          {controles.principal === "pausar" && (
            <button type="button" className="sn-botao sn-botao-primario wf-btn wf-principal" title="Pausar (Espaço)" onClick={() => void acoes.timer("pausar")}>
              <Pause className="icone-sm" strokeWidth={1.75} aria-hidden />
              Pausar
            </button>
          )}
          {controles.principal === "iniciar" && (
            <button
              type="button"
              className="sn-botao sn-botao-primario wf-btn wf-principal"
              title={agora.situacao === "pausado" ? "Continuar (Espaço)" : "Iniciar (Espaço)"}
              onClick={() => void acoes.timer("iniciar")}
            >
              <Play className="icone-sm" strokeWidth={1.75} aria-hidden />
              Iniciar
            </button>
          )}
          {controles.principal === "concluir" && (
            <button type="button" className="sn-botao sn-botao-primario wf-btn wf-principal" title="Concluir (Ctrl+Enter)" onClick={() => void acoes.concluir(tarefa.titulo)}>
              <CircleCheck className="icone-sm" strokeWidth={1.75} aria-hidden />
              Concluir
            </button>
          )}
          {controles.reiniciar !== "oculto" && (
            <button
              type="button"
              className="sn-botao wf-btn wf-so-icone"
              aria-label="Reiniciar o timer"
              title="Reiniciar o timer (Ctrl+R)"
              disabled={controles.reiniciar === "desabilitado"}
              onClick={() => void acoes.timer("reiniciar")}
            >
              <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
            </button>
          )}
          {controles.estender && (
            <>
              <button type="button" className="sn-botao wf-btn" title="Somar 5 minutos (Ctrl+5)" onClick={() => void acoes.timer("estender", 5)}>
                +5 min
              </button>
              <button type="button" className="sn-botao wf-btn" title="Somar 15 minutos (Ctrl+1)" onClick={() => void acoes.timer("estender", 15)}>
                +15 min
              </button>
            </>
          )}
        </div>
      )}

      <p className="wf-proxima" title={
          proxima !== null
            ? `Próxima: ${proxima.nome} · ${proxima.duracao}${proxima.horario !== null ? ` · ${proxima.horario}` : ""}`
            : undefined
        }>
        {proxima !== null ? (
          <>
            <span className="wf-elipse">Próxima: {proxima.nome}</span>
            <span className="wf-fixo">· {proxima.duracao}</span>
            {proxima.horario !== null && <span className="wf-fixo">· {proxima.horario}</span>}
          </>
        ) : (
          <span className="wf-elipse">Última da fila. Depois dela, a fila fica vazia.</span>
        )}
      </p>
    </div>
  );
}

export function CardFoco(props: PropsCardFoco) {
  const { uso, modo, filaAberta, erroJanela, aoErroJanela, aoMedir } = props;
  const { foco, agora, acoes, erro, erroAcao } = uso;
  const [popoverAberto, setPopoverAberto] = useState(false);
  const cardRef = useRef<HTMLElement>(null);
  const avisoConclusao = useAvisoConclusao(uso);
  useMedidaCard(cardRef, aoMedir);

  // O popover só existe para a tarefa sem timer: se a situação muda, ele fecha.
  const semTimer = agora.situacao === "sem-timer";
  useEffect(() => {
    if (!semTimer) setPopoverAberto(false);
  }, [semTimer]);

  const classes = [
    "fl-card",
    "wf-card-janela",
    agora.situacao === "esgotado" ? "wf-esgotado" : "",
    agora.situacao === "pausado" ? "wf-pausado" : "",
    filaAberta ? "wf-fila-aberta" : "",
    modo === "bolinha" ? "wf-no-card" : "",
  ]
    .filter(Boolean)
    .join(" ");

  const mensagemErro = erroJanela ?? erroAcao;

  return (
    <section ref={cardRef} className={classes} aria-label="Widget de Foco">
      <Barra props={props} />
      {foco === null ? (
        erro !== null ? (
          <div className="wf-corpo" role="alert">
            <p className="sn-aviso sn-aviso-erro sn-aviso-compacto">
              <CircleAlert className="icone-md" strokeWidth={1.75} aria-hidden />
              <span>Não consegui ler a Fila de Foco. {erro}</span>
            </p>
            <button type="button" className="sn-botao" onClick={() => void acoes.recarregar()}>
              <Undo2 className="icone-sm" strokeWidth={1.75} aria-hidden />
              Tentar de novo
            </button>
          </div>
        ) : (
          <p className="wf-carregando" role="status">
            Carregando…
          </p>
        )
      ) : (
        <div className="wf-corpos">
          {mensagemErro !== null && (
            <div className="sn-aviso sn-aviso-erro sn-aviso-compacto wf-aviso-card" role="alert">
              <CircleAlert className="icone-md" strokeWidth={1.75} aria-hidden />
              <div className="sn-aviso-corpo">
                <span>{mensagemErro}</span>
                <div className="sn-aviso-acoes">
                  <button
                    type="button"
                    className="sn-botao sn-botao-discreto"
                    onClick={() => {
                      acoes.limparErroAcao();
                      aoErroJanela(null);
                    }}
                  >
                    Dispensar
                  </button>
                </div>
              </div>
            </div>
          )}
          {agora.situacao === "sem-tarefa" ? (
            <>
              <div className="wf-vazio">
                <CircleCheck strokeWidth={1.75} aria-hidden />
                <p className="wf-vazio-titulo">Nada pendente. Bom trabalho.</p>
              </div>
              <div className="wf-corpo">
                <FormularioRapido aoAdicionar={(titulo, minutos, horario) => acoes.adicionar(titulo, minutos, horario)} />
                {filaAberta && <ConcluidasHoje uso={uso} />}
              </div>
            </>
          ) : (
            <>
              <TarefaAtual
                uso={uso}
                popoverAberto={popoverAberto}
                aoAbrirPopover={() => setPopoverAberto(true)}
                aoFecharPopover={() => setPopoverAberto(false)}
              />
              {avisoConclusao !== null && (
                <div className="wf-corpo">
                  <div className="wf-toast" role="status" aria-live="polite">
                    <span className="wf-toast-txt">
                      <CircleCheck className="icone-sm" strokeWidth={1.75} aria-hidden />
                      {avisoConclusao}
                    </span>
                  </div>
                </div>
              )}
              {filaAberta && (
                <>
                  <hr className="wf-divisor" />
                  <FilaWidget uso={uso} />
                </>
              )}
            </>
          )}
        </div>
      )}
    </section>
  );
}
