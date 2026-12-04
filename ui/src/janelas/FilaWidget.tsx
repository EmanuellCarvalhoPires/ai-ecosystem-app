// Fila aberta do widget de Foco (tela widget-fila do artefato): adicionar tarefa, pendentes com
// reordenar (arrastar ou Alt+seta), editar, pular para esta e remover, e as concluídas de hoje.
// A tarefa atual (primeira pendente) fica no cartão; aqui entram as seguintes.
import { useRef, useState, type FormEvent, type KeyboardEvent, type PointerEvent } from "react";
import {
  ArrowUpToLine,
  Check,
  ChevronRight,
  CircleCheck,
  Clock,
  CornerDownLeft,
  GripVertical,
  Pencil,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import type { TarefaFoco } from "../telas/sticky-notes/apiSticky";
import { DURACOES_RAPIDAS, formatarMinutos, rotuloDuracao, textoDeDuracao } from "../telas/sticky-notes/duracao";
import { EtiquetaHorario } from "../telas/sticky-notes/EtiquetaHorario";
import type { UsoFoco } from "../telas/sticky-notes/estadoFoco";
import {
  destinoPorTeclado,
  duracaoDaEdicao,
  duracaoDoFormulario,
  ehDeHoje,
  horaConclusao,
  horarioDoFormulario,
  indiceDeSoltura,
  indiceDestacado,
} from "../telas/sticky-notes/focoLogica";
import { textoDeHorario } from "../telas/sticky-notes/horario";
import { indicesPularPara } from "./widgetLogica";

type AoAdicionar = (titulo: string, minutos: number | null, horario: string | null) => Promise<boolean>;

/** Campo opcional "Horário" dos formulários (digitação livre: 15:30, 15h30, 9h). */
function CampoHorario({
  valor,
  aoMudar,
  invalido,
}: {
  valor: string;
  aoMudar: (texto: string) => void;
  invalido: boolean;
}) {
  return (
    <label className="wf-campo-horario">
      <span className="wf-rotulo">
        <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />
        Horário
      </span>
      <input
        className="sn-campo"
        type="text"
        inputMode="text"
        autoComplete="off"
        placeholder="Sem horário"
        title="Opcional. Digite como 15:30, 15h30 ou 9h."
        value={valor}
        aria-invalid={invalido ? true : undefined}
        onChange={(e) => aoMudar(e.target.value)}
      />
    </label>
  );
}

/** Chips de duração do formulário; clicar no marcado desmarca ("Sem timer"). */
export function ChipsDuracao({
  escolha,
  aoEscolher,
  rotulo,
}: {
  escolha: number | null;
  aoEscolher: (minutos: number | null) => void;
  rotulo: string;
}) {
  return (
    <div className="wf-chips" role="group" aria-label={rotulo}>
      {DURACOES_RAPIDAS.map((min) => (
        <button
          key={min}
          type="button"
          className="wf-chip"
          aria-pressed={escolha === min}
          onClick={() => aoEscolher(escolha === min ? null : min)}
        >
          {escolha === min && <Check strokeWidth={1.75} aria-hidden />}
          {formatarMinutos(min)}
        </button>
      ))}
    </div>
  );
}

/** Formulário "Adicionar tarefa" da fila aberta. */
function FormularioAdicionar({ aoAdicionar }: { aoAdicionar: AoAdicionar }) {
  const [titulo, setTitulo] = useState("");
  const [escolha, setEscolha] = useState<number | null>(null);
  const [horario, setHorario] = useState("");
  const [erro, setErro] = useState<string | null>(null);

  async function enviar(e: FormEvent) {
    e.preventDefault();
    const nome = titulo.trim();
    if (nome === "") return;
    const duracao = duracaoDoFormulario(escolha, "");
    if (!duracao.ok) return;
    const hora = horarioDoFormulario(horario);
    if (!hora.ok) {
      setErro(hora.motivo);
      return;
    }
    setErro(null);
    if (await aoAdicionar(nome, duracao.minutos, hora.horario)) {
      setTitulo("");
      setEscolha(null);
      setHorario("");
    }
  }

  return (
    <form className="wf-adicionar" onSubmit={(e) => void enviar(e)}>
      <div className="wf-linha-campo">
        <label className="wf-campo-rotulo">
          <span className="wf-rotulo">Adicionar tarefa</span>
          <input
            className="sn-campo"
            type="text"
            placeholder="Nome da tarefa"
            value={titulo}
            onChange={(e) => setTitulo(e.target.value)}
          />
        </label>
        <button
          type="submit"
          className="sn-botao wf-btn wf-so-icone"
          aria-label="Adicionar tarefa"
          title="Adicionar (Enter)"
          disabled={titulo.trim() === ""}
        >
          <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
        </button>
      </div>
      <ChipsDuracao escolha={escolha} aoEscolher={setEscolha} rotulo="Duração da tarefa" />
      <CampoHorario
        valor={horario}
        aoMudar={(texto) => {
          setHorario(texto);
          setErro(null);
        }}
        invalido={erro !== null}
      />
      {erro !== null && (
        <p className="wf-dica-teclas wf-dica-erro" role="alert">
          {erro}
        </p>
      )}
    </form>
  );
}

/** Linha em edição: nome e duração com OK e cancelar. */
function LinhaEdicao({
  tarefa,
  aoSalvar,
  aoCancelar,
}: {
  tarefa: TarefaFoco;
  aoSalvar: AoAdicionar;
  aoCancelar: () => void;
}) {
  const [titulo, setTitulo] = useState(tarefa.titulo);
  const [duracao, setDuracao] = useState(textoDeDuracao(tarefa.duracao_min));
  const [horario, setHorario] = useState(textoDeHorario(tarefa.horario));
  const [erro, setErro] = useState<string | null>(null);

  async function salvar(e: FormEvent) {
    e.preventDefault();
    const nome = titulo.trim();
    if (nome === "") {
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
    if (await aoSalvar(nome, lida.minutos, hora.horario)) aoCancelar();
  }

  function aoTeclar(e: KeyboardEvent<HTMLFormElement>) {
    if (e.key === "Escape") {
      e.stopPropagation();
      aoCancelar();
    }
  }

  return (
    <form className="wf-edicao" onSubmit={(e) => void salvar(e)} onKeyDown={aoTeclar}>
      <input
        className="sn-campo"
        type="text"
        value={titulo}
        autoFocus
        aria-label="Nome da tarefa"
        onChange={(e) => {
          setTitulo(e.target.value);
          setErro(null);
        }}
      />
      <input
        className="sn-campo wf-edicao-dur"
        type="text"
        value={duracao}
        placeholder="Sem timer"
        aria-label="Duração (vazio: sem timer)"
        aria-invalid={erro !== null}
        onChange={(e) => {
          setDuracao(e.target.value);
          setErro(null);
        }}
      />
      <input
        className="sn-campo wf-edicao-hor"
        type="text"
        value={horario}
        placeholder="Sem horário"
        aria-label="Horário (vazio: sem horário)"
        aria-invalid={erro !== null}
        onChange={(e) => {
          setHorario(e.target.value);
          setErro(null);
        }}
      />
      <button type="submit" className="sn-botao sn-botao-primario wf-btn wf-so-icone" aria-label="Salvar a tarefa" title="Salvar (Enter)">
        <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
      </button>
      <button type="button" className="sn-botao wf-btn wf-so-icone" aria-label="Cancelar a edição" title="Cancelar (Esc)" onClick={aoCancelar}>
        <X className="icone-sm" strokeWidth={1.75} aria-hidden />
      </button>
      {erro !== null && (
        <p className="wf-dica-teclas wf-dica-erro" role="alert">
          {erro}
        </p>
      )}
    </form>
  );
}

/** Concluídas de hoje, recolhidas por padrão. */
export function ConcluidasHoje({ uso }: { uso: UsoFoco }) {
  const concluidas = (uso.foco?.fila.concluidas ?? []).filter((c) => ehDeHoje(c.concluida_em, uso.agoraMs));
  if (concluidas.length === 0) return null;
  return (
    <details className="wf-concluidas">
      <summary>
        <ChevronRight className="icone-sm" strokeWidth={1.75} aria-hidden />
        Concluídas hoje ({concluidas.length})
      </summary>
      <ul>
        {concluidas.map((c) => (
          <li key={`${c.titulo}-${c.concluida_em}`}>
            <CircleCheck className="icone-sm" strokeWidth={1.75} aria-hidden />
            <span title={c.titulo}>{c.titulo}</span>
            <EtiquetaHorario horario={c.horario} classe="wf-fixo" />
            <span className="wf-fixo">{formatarMinutos(c.gasto_min)}</span>
            <time className="wf-fixo" dateTime={c.concluida_em}>
              {horaConclusao(c.concluida_em)}
            </time>
          </li>
        ))}
      </ul>
    </details>
  );
}

/** Conteúdo da fila aberta: pendentes seguintes, formulário de adicionar e concluídas. */
export function FilaWidget({ uso }: { uso: UsoFoco }) {
  const { foco, acoes } = uso;
  const listaRef = useRef<HTMLUListElement>(null);
  const [editando, setEditando] = useState<number | null>(null);
  const [arrasto, setArrasto] = useState<{ de: number; para: number } | null>(null);
  if (foco === null) return null;

  const seguintes = foco.fila.pendentes.slice(1);
  const destacada = indiceDestacado(foco.fila.pendentes, uso.destaque);

  function mover(de: number, para: number, tarefa: TarefaFoco) {
    if (de === para) return;
    void acoes.mover(de + 1, para + 1, tarefa.titulo);
  }

  function pularPara(posicao: number, tarefa: TarefaFoco) {
    setEditando(null);
    const { de, para } = indicesPularPara(posicao);
    void acoes.mover(de, para, tarefa.titulo);
  }

  function aoTeclarLinha(e: KeyboardEvent<HTMLLIElement>, posicao: number, tarefa: TarefaFoco) {
    if (!e.altKey || e.target !== e.currentTarget) return;
    const destino = destinoPorTeclado(posicao, seguintes.length, e.key);
    if (destino === null) return;
    e.preventDefault();
    mover(posicao, destino, tarefa);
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
    const tarefa = seguintes[de];
    if (tarefa !== undefined) mover(de, para, tarefa);
  }

  return (
    <div className="wf-corpo">
      {seguintes.length > 0 && (
        <div className="wf-secao">
          <h2 className="wf-titulo-secao">
            Pendentes <span className="wf-cont">{seguintes.length}</span>
          </h2>
          <ul className="wf-lista" ref={listaRef}>
            {seguintes.map((tarefa, i) => {
              const alvo = arrasto !== null && arrasto.para === i && arrasto.de !== i;
              const classe = [
                "wf-item",
                editando === i ? "editando" : "",
                destacada === i + 1 ? "sn-destaque-horario" : "",
                arrasto?.de === i ? "arrastando" : "",
                alvo ? (arrasto.de > i ? "soltar-acima" : "soltar-abaixo") : "",
              ]
                .filter(Boolean)
                .join(" ");
              return (
                <li key={`${i}-${tarefa.titulo}`} className={classe} data-item tabIndex={-1} onKeyDown={(e) => aoTeclarLinha(e, i, tarefa)}>
                  {editando === i ? (
                    <LinhaEdicao
                      tarefa={tarefa}
                      aoSalvar={(titulo, minutos, horario) => acoes.editar(i + 1, tarefa.titulo, titulo, minutos, horario)}
                      aoCancelar={() => setEditando(null)}
                    />
                  ) : (
                    <>
                      <span
                        className="wf-alca-item"
                        tabIndex={0}
                        role="button"
                        aria-label={`Reordenar: ${tarefa.titulo}. Alt mais seta para cima ou para baixo`}
                        title="Arrastar para reordenar (Alt+↑ ou Alt+↓)"
                        onPointerDown={(e) => iniciarArrasto(e, i)}
                        onPointerMove={andarArrasto}
                        onPointerUp={soltarArrasto}
                        onPointerCancel={() => setArrasto(null)}
                        onKeyDown={(e) => {
                          if (!e.altKey) return;
                          const destino = destinoPorTeclado(i, seguintes.length, e.key);
                          if (destino === null) return;
                          e.preventDefault();
                          e.stopPropagation();
                          mover(i, destino, tarefa);
                        }}
                      >
                        <GripVertical className="icone-sm" strokeWidth={1.75} aria-hidden />
                      </span>
                      <span className="wf-item-texto">
                        <span className="wf-item-nome" title={tarefa.titulo}>
                          {tarefa.titulo}
                        </span>
                        <EtiquetaHorario horario={tarefa.horario} classe="wf-horario-item" />
                        <span className="wf-dur">{rotuloDuracao(tarefa.duracao_min)}</span>
                      </span>
                      <span className="wf-acoes">
                        <button type="button" className="wf-acao" aria-label={`Editar: ${tarefa.titulo}`} title="Editar" onClick={() => setEditando(i)}>
                          <Pencil strokeWidth={1.75} aria-hidden />
                        </button>
                        <button
                          type="button"
                          className="wf-acao"
                          aria-label={`Pular para esta: ${tarefa.titulo}`}
                          title="Pular para esta"
                          onClick={() => pularPara(i, tarefa)}
                        >
                          <ArrowUpToLine strokeWidth={1.75} aria-hidden />
                        </button>
                        <button
                          type="button"
                          className="wf-acao perigo"
                          aria-label={`Remover: ${tarefa.titulo}`}
                          title="Remover"
                          onClick={() => void acoes.remover(i + 1, tarefa.titulo)}
                        >
                          <Trash2 strokeWidth={1.75} aria-hidden />
                        </button>
                      </span>
                    </>
                  )}
                </li>
              );
            })}
          </ul>
        </div>
      )}
      <FormularioAdicionar aoAdicionar={(titulo, minutos, horario) => acoes.adicionar(titulo, minutos, horario)} />
      <ConcluidasHoje uso={uso} />
    </div>
  );
}

/** Formulário rápido do estado vazio: "Qual a próxima tarefa?". */
export function FormularioRapido({ aoAdicionar }: { aoAdicionar: AoAdicionar }) {
  const [titulo, setTitulo] = useState("");
  const [escolha, setEscolha] = useState<number | null>(null);
  const [horario, setHorario] = useState("");
  const [erro, setErro] = useState<string | null>(null);

  async function enviar(e: FormEvent) {
    e.preventDefault();
    const nome = titulo.trim();
    if (nome === "") return;
    const hora = horarioDoFormulario(horario);
    if (!hora.ok) {
      setErro(hora.motivo);
      return;
    }
    setErro(null);
    if (await aoAdicionar(nome, escolha, hora.horario)) {
      setTitulo("");
      setEscolha(null);
      setHorario("");
    }
  }

  return (
    <form className="wf-adicionar" onSubmit={(e) => void enviar(e)}>
      <label className="wf-campo-rotulo">
        <span className="wf-rotulo">Qual a próxima tarefa?</span>
        <span className="wf-campo-enter">
          <input
            className="sn-campo"
            type="text"
            placeholder="Digite e tecle Enter"
            value={titulo}
            autoFocus
            onChange={(e) => setTitulo(e.target.value)}
          />
          <CornerDownLeft className="icone-sm" strokeWidth={1.75} aria-hidden />
        </span>
      </label>
      <ChipsDuracao escolha={escolha} aoEscolher={setEscolha} rotulo="Duração opcional" />
      <CampoHorario
        valor={horario}
        aoMudar={(texto) => {
          setHorario(texto);
          setErro(null);
        }}
        invalido={erro !== null}
      />
      {erro !== null ? (
        <p className="wf-dica-teclas wf-dica-erro" role="alert">
          {erro}
        </p>
      ) : (
        <p className="wf-dica-teclas">Duração e horário são opcionais. Enter adiciona e começa a fila.</p>
      )}
    </form>
  );
}
