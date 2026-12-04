// Corpo do módulo na visão Fila de Foco: cartão Agora com o timer ao vivo, formulário para
// adicionar tarefas, fila reordenável (arrastar ou Alt+setas, edição inline, remover) e
// as concluídas de hoje. O estado vem de `useFoco`.
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import {
  AppWindow,
  CheckCircle2,
  CircleAlert,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Clock,
  FileText,
  GripVertical,
  ListChecks,
  Pause,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  SkipForward,
  Timer,
  Trash2,
  X,
} from "lucide-react";
import { mensagemDeErro } from "../../api";
import { ScreenHeader } from "../../componentes/ScreenHeader";
import { avisar } from "../comum/avisos";
import { mostrarToast } from "./acoesSticky";
import { EtiquetaHorario } from "./EtiquetaHorario";
import { janelaFocoAbrir, stickyConfigLer, type TarefaConcluida, type TarefaFoco } from "./apiSticky";
import {
  DURACOES_RAPIDAS,
  descreverRelogio,
  formatarMinutos,
  formatarRelogio,
  rotuloDuracao,
  textoDeDuracao,
  totalGastoMin,
} from "./duracao";
import { useFoco } from "./estadoFoco";
import { textoDeHorario } from "./horario";
import {
  destinoPorTeclado,
  duracaoDaEdicao,
  duracaoDoFormulario,
  ehDeHoje,
  horaConclusao,
  horarioDoFormulario,
  indiceDeSoltura,
  indiceDestacado,
  rotuloSituacao,
  textoConcluidasHoje,
  textoPendentes,
  type EscolhaDuracao,
} from "./focoLogica";

const NOME_ARQUIVO_FILA = "Fila de Foco.md";

function rotuloChip(min: EscolhaDuracao): string {
  return min === null ? "Sem timer" : formatarMinutos(min);
}

/** Formulário Adicionar tarefa (também aparece sob o estado de fila vazia). */
function FormularioAdicionar({
  placeholder,
  duracaoPadrao,
  aoAdicionar,
}: {
  placeholder: string;
  duracaoPadrao: number | null;
  aoAdicionar: (titulo: string, minutos: number | null, horario: string | null) => Promise<boolean>;
}) {
  const [titulo, setTitulo] = useState("");
  const [escolha, setEscolha] = useState<EscolhaDuracao>(duracaoPadrao);
  const [manual, setManual] = useState("");
  const [horario, setHorario] = useState("");
  const [erroHorario, setErroHorario] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [enviando, setEnviando] = useState(false);
  const campoTitulo = useRef<HTMLInputElement>(null);

  // A duração padrão vem da configuração, que chega depois da primeira exibição.
  useEffect(() => {
    setEscolha(duracaoPadrao);
  }, [duracaoPadrao]);

  async function enviar() {
    const nome = titulo.trim();
    if (nome === "") {
      setErro("Digite o que você vai fazer.");
      campoTitulo.current?.focus();
      return;
    }
    const duracao = duracaoDoFormulario(escolha, manual);
    if (!duracao.ok) {
      setErro(duracao.motivo);
      return;
    }
    const hora = horarioDoFormulario(horario);
    if (!hora.ok) {
      setErro(hora.motivo);
      setErroHorario(true);
      return;
    }
    setErro(null);
    setErroHorario(false);
    setEnviando(true);
    const ok = await aoAdicionar(nome, duracao.minutos, hora.horario);
    setEnviando(false);
    if (ok) {
      setTitulo("");
      setManual("");
      setHorario("");
      setEscolha(duracaoPadrao);
      campoTitulo.current?.focus();
    }
  }

  const chips: EscolhaDuracao[] = [...DURACOES_RAPIDAS, null];

  return (
    <section className="sn-cartao sn-form-add" aria-label="Adicionar tarefa">
      <h2>Adicionar tarefa</h2>
      <label className="sn-grupo-campo">
        <span className="rotulo">O que você vai fazer agora?</span>
        <input
          ref={campoTitulo}
          className="sn-campo"
          type="text"
          placeholder={placeholder}
          autoComplete="off"
          value={titulo}
          onChange={(e) => {
            setTitulo(e.target.value);
            setErro(null);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              void enviar();
            }
          }}
        />
      </label>
      <div className="sn-form-duracao">
        <div className="sn-grupo-campo">
          <span className="rotulo">Duração</span>
          <div className="sn-chips" role="group" aria-label="Duração da tarefa">
            {chips.map((min) => (
              <button
                key={min ?? "sem"}
                type="button"
                className="sn-chip"
                aria-pressed={manual.trim() === "" && escolha === min}
                onClick={() => {
                  setEscolha(min);
                  setManual("");
                  setErro(null);
                }}
              >
                {rotuloChip(min)}
              </button>
            ))}
          </div>
        </div>
        <label className="sn-grupo-campo sn-campo-manual">
          <span className="rotulo">Outra duração</span>
          <input
            className="sn-campo"
            type="text"
            inputMode="text"
            placeholder="ex.: 1h30 ou 50 min"
            autoComplete="off"
            value={manual}
            aria-invalid={erro !== null && !erroHorario && manual.trim() !== "" ? true : undefined}
            onChange={(e) => {
              setManual(e.target.value);
              setErro(null);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void enviar();
              }
            }}
          />
        </label>
        <label className="sn-grupo-campo sn-campo-horario">
          <span className="rotulo">Horário (opcional)</span>
          <input
            className="sn-campo"
            type="text"
            inputMode="text"
            placeholder="ex.: 15:30 ou 15h30"
            autoComplete="off"
            value={horario}
            aria-invalid={erro !== null && erroHorario ? true : undefined}
            onChange={(e) => {
              setHorario(e.target.value);
              setErro(null);
              setErroHorario(false);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void enviar();
              }
            }}
          />
        </label>
      </div>
      {erro !== null && (
        <p className="sn-erro-campo" role="alert">
          <CircleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
          {erro}
        </p>
      )}
      <div className="sn-form-rodape">
        <p className="legenda">
          <kbd>Enter</kbd> adiciona ao fim da fila. Digitar em "Outra duração" troca o atalho escolhido. O horário é
          independente do timer.
        </p>
        <button type="button" className="sn-botao sn-botao-primario" disabled={enviando} onClick={() => void enviar()}>
          <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
          Adicionar
        </button>
      </div>
    </section>
  );
}

/** Linha da fila em edição: nome e duração, Enter salva e Esc cancela. */
function LinhaEdicao({
  posicao,
  tarefa,
  aoSalvar,
  aoCancelar,
}: {
  posicao: number;
  tarefa: TarefaFoco;
  aoSalvar: (titulo: string, minutos: number | null, horario: string | null) => Promise<boolean>;
  aoCancelar: () => void;
}) {
  const [titulo, setTitulo] = useState(tarefa.titulo);
  const [duracao, setDuracao] = useState(textoDeDuracao(tarefa.duracao_min));
  const [horario, setHorario] = useState(textoDeHorario(tarefa.horario));
  const [erro, setErro] = useState<string | null>(null);

  async function salvar() {
    if (titulo.trim() === "") {
      setErro("Digite o nome da tarefa.");
      return;
    }
    const lida = duracaoDaEdicao(duracao);
    if (!lida.ok) {
      setErro(lida.motivo);
      return;
    }
    const hora = horarioDoFormulario(horario);
    if (!hora.ok) {
      setErro(hora.motivo);
      return;
    }
    setErro(null);
    if (await aoSalvar(titulo.trim(), lida.minutos, hora.horario)) aoCancelar();
  }

  function aoTeclar(e: KeyboardEvent<HTMLElement>) {
    if (e.key === "Enter") {
      e.preventDefault();
      void salvar();
    } else if (e.key === "Escape") {
      e.preventDefault();
      aoCancelar();
    }
  }

  return (
    <li className="sn-item-fila editando" aria-label={`Editando a tarefa ${posicao}`}>
      <span className="sn-alca" aria-hidden="true">
        <GripVertical className="icone-md" strokeWidth={1.75} />
      </span>
      <span className="sn-ordem">{posicao}</span>
      <div className="sn-edicao" role="group" aria-label={`Editar tarefa ${posicao}`} onKeyDown={aoTeclar}>
        <label className="sn-grupo-campo sn-campo-nome">
          <span className="rotulo">Nome da tarefa</span>
          <input
            className="sn-campo"
            type="text"
            value={titulo}
            autoFocus
            onChange={(e) => {
              setTitulo(e.target.value);
              setErro(null);
            }}
          />
        </label>
        <label className="sn-grupo-campo sn-campo-dur">
          <span className="rotulo">Duração</span>
          <input
            className="sn-campo"
            type="text"
            value={duracao}
            placeholder="ex.: 1h30"
            onChange={(e) => {
              setDuracao(e.target.value);
              setErro(null);
            }}
          />
        </label>
        <label className="sn-grupo-campo sn-campo-hor">
          <span className="rotulo">Horário</span>
          <input
            className="sn-campo"
            type="text"
            value={horario}
            placeholder="Sem horário"
            onChange={(e) => {
              setHorario(e.target.value);
              setErro(null);
            }}
          />
        </label>
        {erro !== null && (
          <p className="sn-erro-campo sn-edicao-erro" role="alert">
            <CircleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
            {erro}
          </p>
        )}
        <div className="sn-acoes-edicao">
          <button type="button" className="sn-botao" onClick={() => void salvar()}>
            Salvar
          </button>
          <button type="button" className="sn-botao sn-botao-discreto" onClick={aoCancelar}>
            Cancelar
          </button>
          <span className="legenda">
            <kbd>Enter</kbd> salva · <kbd>Esc</kbd> cancela
          </span>
        </div>
      </div>
    </li>
  );
}

export function FilaFoco({ aoAbrirNota }: { aoAbrirNota: (caminho: string) => void }) {
  const { foco, erro, erroAcao, agora, acoes, destaque } = useFoco();
  const [duracaoPadrao, setDuracaoPadrao] = useState<number | null>(null);
  const [pasta, setPasta] = useState<string | null>(null);
  const [editando, setEditando] = useState<number | null>(null);
  const [arrasto, setArrasto] = useState<{ de: number; para: number } | null>(null);
  const listaRef = useRef<HTMLOListElement>(null);

  useEffect(() => {
    let ativo = true;
    stickyConfigLer()
      .then((c) => {
        if (!ativo) return;
        setDuracaoPadrao(c.duracao_padrao_min);
        setPasta(c.pasta);
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
    };
  }, []);

  // Esc cancela o arraste em andamento.
  useEffect(() => {
    if (arrasto === null) return;
    function aoTeclar(e: globalThis.KeyboardEvent) {
      if (e.key === "Escape") setArrasto(null);
    }
    window.addEventListener("keydown", aoTeclar);
    return () => window.removeEventListener("keydown", aoTeclar);
  }, [arrasto]);

  const pendentes = foco?.fila.pendentes ?? [];
  const fila = pendentes.slice(1);
  const concluidasHoje = useMemo(
    () => (foco?.fila.concluidas ?? []).filter((c) => ehDeHoje(c.concluida_em, Date.now())),
    [foco],
  );

  if (foco === null) {
    return (
      <div className="tela-estrutura-fixa">
        <ScreenHeader titulo="Fila de Foco" meta={NOME_ARQUIVO_FILA} />
        <div className="tela-estrutura-corpo-leitura sn-corpo sn-corpo-leitura">
          {erro !== null ? (
            <div className="sn-aviso sn-aviso-erro" role="alert">
              <CircleAlert className="icone-md" strokeWidth={1.75} aria-hidden />
              <div className="sn-aviso-corpo">
                <strong>Não consegui ler o {NOME_ARQUIVO_FILA}</strong>
                <span>{erro}</span>
                <div className="sn-aviso-acoes">
                  <button type="button" className="sn-botao" onClick={() => void acoes.recarregar()}>
                    <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Tentar de novo
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <p className="legenda" role="status">
              Lendo a fila...
            </p>
          )}
        </div>
      </div>
    );
  }

  const atual = agora.tarefa;
  const indiceEmDestaque = indiceDestacado(pendentes, destaque);

  async function abrirWidget() {
    try {
      await janelaFocoAbrir();
    } catch (e) {
      avisar(`Não consegui abrir o widget de Foco. ${mensagemDeErro(e)}`, { tipo: "erro", duracaoMs: 8000 });
    }
  }

  function abrirHistorico() {
    if (pasta === null) return;
    aoAbrirNota(`${pasta.replace(/\/+$/, "")}/${NOME_ARQUIVO_FILA}`);
  }

  async function adicionar(titulo: string, minutos: number | null, horario: string | null): Promise<boolean> {
    const indiceNovo = pendentes.length;
    const ok = await acoes.adicionar(titulo, minutos, horario);
    if (ok) {
      mostrarToast("Tarefa adicionada", {
        rotulo: "Desfazer",
        executar: () => void acoes.remover(indiceNovo, titulo),
      });
    }
    return ok;
  }

  async function remover(posicaoNaFila: number, tarefa: TarefaFoco) {
    const indice = posicaoNaFila + 1;
    if (!(await acoes.remover(indice, tarefa.titulo))) return;
    mostrarToast("Tarefa removida", {
      rotulo: "Desfazer",
      executar: () => {
        void (async () => {
          if (!(await acoes.adicionar(tarefa.titulo, tarefa.duracao_min, tarefa.horario))) return;
          const total = (foco?.fila.pendentes.length ?? 0) - 1;
          if (indice < total) await acoes.mover(total, indice, tarefa.titulo);
        })();
      },
    });
  }

  function mover(de: number, para: number, tarefa: TarefaFoco) {
    if (de === para) return;
    void acoes.mover(de + 1, para + 1, tarefa.titulo);
  }

  function aoTeclarLinha(e: KeyboardEvent<HTMLLIElement>, posicao: number, tarefa: TarefaFoco) {
    if (!e.altKey || e.target !== e.currentTarget) return;
    const destino = destinoPorTeclado(posicao, fila.length, e.key);
    if (destino === null) return;
    e.preventDefault();
    mover(posicao, destino, tarefa);
    // Mantém o foco na linha movida.
    const lista = e.currentTarget.parentElement;
    window.requestAnimationFrame(() => {
      lista?.querySelectorAll<HTMLElement>("li[data-item]")[destino]?.focus();
    });
  }

  function iniciarArrasto(e: PointerEvent<HTMLElement>, posicao: number) {
    if (e.button !== 0 || editando !== null) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    setArrasto({ de: posicao, para: posicao });
  }

  function andarArrasto(e: PointerEvent<HTMLElement>) {
    if (arrasto === null) return;
    const itens = listaRef.current?.querySelectorAll<HTMLElement>("li[data-item]");
    if (!itens) return;
    const centros = Array.from(itens).map((el) => {
      const r = el.getBoundingClientRect();
      return r.top + r.height / 2;
    });
    const para = indiceDeSoltura(centros, e.clientY);
    setArrasto((a) => (a === null || a.para === para ? a : { ...a, para }));
  }

  function soltarArrasto(e: PointerEvent<HTMLElement>) {
    if (arrasto === null) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    const { de, para } = arrasto;
    setArrasto(null);
    const tarefa = fila[de];
    if (tarefa !== undefined) mover(de, para, tarefa);
  }

  const tempoRestante = agora.restanteSeg;
  const esgotado = agora.situacao === "esgotado";
  const rodando = agora.situacao === "rodando";
  const semTimer = agora.situacao === "sem-timer";
  const concluidasTotal = foco.fila.concluidas.length;
  const gastoTotal = totalGastoMin(concluidasHoje);
  const metaCab = `${textoPendentes(pendentes.length)} · ${textoConcluidasHoje(concluidasHoje.length)} · ${NOME_ARQUIVO_FILA}`;

  return (
    <div className="tela-estrutura-fixa">
      <ScreenHeader
        titulo="Fila de Foco"
        meta={metaCab}
        acoes={
          <button
            type="button"
            className="sn-botao sn-botao-primario"
            title="Abre o widget compacto no canto da tela"
            onClick={() => void abrirWidget()}
          >
            <AppWindow className="icone-sm" strokeWidth={1.75} aria-hidden />
            <span>Abrir widget de Foco</span>
          </button>
        }
      />
      <div className="tela-estrutura-corpo-leitura sn-corpo sn-corpo-leitura">
        {erroAcao !== null && (
          <div className="sn-aviso sn-aviso-alerta" role="alert">
            <CircleAlert className="icone-md" strokeWidth={1.75} aria-hidden />
            <div className="sn-aviso-corpo">
              <strong>Não deu para concluir a ação</strong>
              <span>{erroAcao}</span>
              <div className="sn-aviso-acoes">
                <button type="button" className="sn-botao" onClick={acoes.limparErroAcao}>
                  <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Dispensar
                </button>
              </div>
            </div>
          </div>
        )}

        {atual !== null ? (
          <section
            className={`sn-cartao sn-agora${indiceEmDestaque === 0 ? " sn-destaque-horario" : ""}`}
            aria-label="Tarefa atual"
          >
            <div className="sn-agora-topo">
              <span className="sn-rotulo-agora">
                <Timer className="icone-sm" strokeWidth={1.75} aria-hidden />
                Agora
              </span>
              <span className="sn-agora-selos">
                <EtiquetaHorario horario={atual.horario} />
                {rotuloSituacao(agora.situacao) !== "" && (
                  <span
                    className={`sn-selo ${rodando ? "sn-selo-ok" : esgotado ? "sn-selo-alerta" : ""}`}
                    role="status"
                  >
                    {rodando && <Play className="icone-sm" strokeWidth={1.75} aria-hidden />}
                    {esgotado && <CircleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />}
                    {rotuloSituacao(agora.situacao)}
                  </span>
                )}
              </span>
            </div>
            <div className="sn-agora-tarefa">
              <label className="sn-alvo-check" title="Concluir tarefa">
                <input
                  type="checkbox"
                  className="sn-check-tarefa"
                  aria-label={`Concluir: ${atual.titulo}`}
                  checked={false}
                  onChange={() => void acoes.concluir(atual.titulo)}
                />
              </label>
              <h2 className="sn-titulo-agora">{atual.titulo}</h2>
            </div>
            {semTimer ? (
              <div className="sn-agora-tempo">
                <span className="legenda">Esta tarefa não tem timer. Defina um tempo para acompanhar:</span>
              </div>
            ) : (
              <>
                <div className="sn-agora-tempo">
                  <span
                    className={`sn-tempo${esgotado ? " esgotado" : ""}`}
                    role="timer"
                    aria-live="off"
                    aria-label={descreverRelogio(tempoRestante)}
                  >
                    {formatarRelogio(tempoRestante)}
                  </span>
                  <span className="legenda">
                    {esgotado ? "de tempo extra" : "restantes"} de {formatarMinutos(agora.duracaoSeg / 60)}
                  </span>
                </div>
                <div
                  className={`sn-progresso sn-progresso-grande${esgotado ? " esgotado" : ""}`}
                  role="progressbar"
                  aria-label="Tempo usado"
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={agora.percentual}
                  style={{ ["--p" as string]: `${agora.percentual}%` }}
                >
                  <span />
                </div>
              </>
            )}
            <div className="sn-agora-controles">
              {semTimer ? (
                DURACOES_RAPIDAS.slice(0, 3).map((min) => (
                  <button key={min} type="button" className="sn-botao" onClick={() => void acoes.timer("definir", min)}>
                    <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />
                    {formatarMinutos(min)}
                  </button>
                ))
              ) : (
                <>
                  <button
                    type="button"
                    className="sn-botao"
                    onClick={() => void acoes.timer(rodando ? "pausar" : "iniciar")}
                  >
                    {rodando ? (
                      <Pause className="icone-sm" strokeWidth={1.75} aria-hidden />
                    ) : (
                      <Play className="icone-sm" strokeWidth={1.75} aria-hidden />
                    )}
                    {rodando ? "Pausar" : "Iniciar"}
                  </button>
                  <button type="button" className="sn-botao" onClick={() => void acoes.timer("reiniciar")}>
                    <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Reiniciar
                  </button>
                  <button type="button" className="sn-botao" onClick={() => void acoes.timer("estender", 5)}>
                    <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />5 min
                  </button>
                  <button type="button" className="sn-botao" onClick={() => void acoes.timer("estender", 15)}>
                    <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
                    15 min
                  </button>
                </>
              )}
              <button
                type="button"
                className="sn-botao sn-botao-discreto sn-empurra"
                title="Pular para a próxima: esta tarefa volta para o fim da fila"
                disabled={pendentes.length < 2}
                onClick={() => void acoes.pular(atual.titulo)}
              >
                <SkipForward className="icone-sm" strokeWidth={1.75} aria-hidden />
                Pular para a próxima
              </button>
            </div>
          </section>
        ) : (
          <div className="sn-cartao">
            <div className="sn-estado-vazio">
              <ListChecks strokeWidth={1.75} aria-hidden />
              <strong>Nada na fila</strong>
              <p>As tarefas que você adicionar aparecem aqui e no widget de Foco. Digite a próxima abaixo.</p>
            </div>
          </div>
        )}

        <FormularioAdicionar
          placeholder={atual === null ? "ex.: Organizar a pasta Anexos do cofre" : "ex.: Responder o e-mail da Acme sobre o SLA"}
          duracaoPadrao={duracaoPadrao}
          aoAdicionar={adicionar}
        />

        {fila.length > 0 && (
          <section className="sn-secao" aria-label="Na fila">
            <div className="sn-cab-secao">
              <h2>Na fila</h2>
              <span className="sn-selo">{fila.length} na fila</span>
            </div>
            <p className="legenda sn-ajuda-fila">
              Arraste pela alça ou use{" "}
              <span>
                <kbd>Alt</kbd> + <kbd>↑</kbd>
              </span>{" "}
              e{" "}
              <span>
                <kbd>Alt</kbd> + <kbd>↓</kbd>
              </span>{" "}
              com a linha selecionada.
            </p>
            <ol className="sn-fila" ref={listaRef}>
              {fila.map((tarefa, posicao) => {
                if (editando === posicao) {
                  return (
                    <LinhaEdicao
                      key={`${posicao}-${tarefa.titulo}`}
                      posicao={posicao + 1}
                      tarefa={tarefa}
                      aoSalvar={(titulo, minutos, horario) =>
                        acoes.editar(posicao + 1, tarefa.titulo, titulo, minutos, horario)
                      }
                      aoCancelar={() => setEditando(null)}
                    />
                  );
                }
                const arrastando = arrasto?.de === posicao;
                const alvo = arrasto !== null && arrasto.para === posicao && arrasto.de !== posicao;
                const sentido = arrasto !== null && arrasto.para < arrasto.de ? "acima" : "abaixo";
                return (
                  <li
                    key={`${posicao}-${tarefa.titulo}`}
                    data-item=""
                    className={`sn-item-fila${arrastando ? " arrastando" : ""}${alvo ? ` soltar-${sentido}` : ""}${
                      indiceEmDestaque === posicao + 1 ? " sn-destaque-horario" : ""
                    }`}
                    tabIndex={0}
                    aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
                    onKeyDown={(e) => aoTeclarLinha(e, posicao, tarefa)}
                  >
                    <span
                      className="sn-alca"
                      aria-hidden="true"
                      onPointerDown={(e) => iniciarArrasto(e, posicao)}
                      onPointerMove={andarArrasto}
                      onPointerUp={soltarArrasto}
                      onPointerCancel={() => setArrasto(null)}
                    >
                      <GripVertical className="icone-md" strokeWidth={1.75} />
                    </span>
                    <span className="sn-ordem">{posicao + 1}</span>
                    <span className="sn-nome-tarefa">{tarefa.titulo}</span>
                    <span className="sn-duracao">
                      <EtiquetaHorario horario={tarefa.horario} />
                      <span className="sn-duracao-timer">
                        {tarefa.duracao_min !== null && <Timer className="icone-sm" strokeWidth={1.75} aria-hidden />}
                        {rotuloDuracao(tarefa.duracao_min)}
                      </span>
                    </span>
                    <div className="sn-acoes-item">
                      <button
                        type="button"
                        className="sn-btn-icone"
                        aria-label={`Editar: ${tarefa.titulo}`}
                        title="Editar"
                        onClick={() => setEditando(posicao)}
                      >
                        <Pencil aria-hidden strokeWidth={1.75} />
                      </button>
                      <button
                        type="button"
                        className="sn-btn-icone"
                        aria-label="Mover para cima"
                        title="Mover para cima (Alt + ↑)"
                        disabled={posicao === 0}
                        onClick={() => mover(posicao, posicao - 1, tarefa)}
                      >
                        <ChevronUp aria-hidden strokeWidth={1.75} />
                      </button>
                      <button
                        type="button"
                        className="sn-btn-icone"
                        aria-label="Mover para baixo"
                        title="Mover para baixo (Alt + ↓)"
                        disabled={posicao === fila.length - 1}
                        onClick={() => mover(posicao, posicao + 1, tarefa)}
                      >
                        <ChevronDown aria-hidden strokeWidth={1.75} />
                      </button>
                      <button
                        type="button"
                        className="sn-btn-icone remover"
                        aria-label={`Remover: ${tarefa.titulo}`}
                        title="Remover"
                        onClick={() => void remover(posicao, tarefa)}
                      >
                        <Trash2 aria-hidden strokeWidth={1.75} />
                      </button>
                    </div>
                  </li>
                );
              })}
            </ol>
          </section>
        )}

        {(concluidasHoje.length > 0 || concluidasTotal > 0) && (
          <details className="sn-secao sn-concluidas" open={concluidasHoje.length > 0}>
            <summary>
              <ChevronRight className="icone-sm sn-chev" strokeWidth={1.75} aria-hidden />
              <h2>Concluídas hoje</h2>
              <span className="sn-selo">{concluidasHoje.length}</span>
              {concluidasHoje.length > 0 && <span className="legenda sn-total">{gastoTotal} min no total</span>}
            </summary>
            <div className="sn-conc-corpo">
              {concluidasHoje.length > 0 && (
                <div className="sn-cartao sn-cartao-lista">
                  <ul className="sn-hist">
                    {concluidasHoje.map((c: TarefaConcluida, i) => (
                      <li key={`${i}-${c.concluida_em}-${c.titulo}`}>
                        <CheckCircle2 className="icone-md sn-icone-feito" strokeWidth={1.75} aria-hidden />
                        <span className="sn-nome-conc">{c.titulo}</span>
                        <span className="sn-meta-conc">
                          <EtiquetaHorario horario={c.horario} /> concluída às <time dateTime={c.concluida_em}>{horaConclusao(c.concluida_em)}</time> · {c.gasto_min} min
                        </span>
                      </li>
                    ))}
                  </ul>
                </div>
              )}
              {pasta !== null && (
                <button
                  type="button"
                  className="sn-link-hist"
                  title={`Abre o arquivo ${NOME_ARQUIVO_FILA}`}
                  onClick={abrirHistorico}
                >
                  <FileText className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Ver histórico completo
                </button>
              )}
            </div>
          </details>
        )}
      </div>
    </div>
  );
}
