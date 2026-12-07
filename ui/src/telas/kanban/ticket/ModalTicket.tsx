import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type DragEvent,
  type MouseEvent,
} from "react";
import { Check, Paperclip } from "lucide-react";
import type { DestinoNota } from "../../../editor/registroEditores";
import { mensagemDeErro } from "../../../api";
import { SELETOR_FOCAVEL, atalhoGlobalBloqueado, destinoDoTab } from "../../../componentes/modalFoco";
import { avisar } from "../../comum/avisos";
import { historicoApp } from "../../../historico/historicoAcoes";
import { atualizarTicketComHistorico, contextoDoQuadro } from "../acoesKanban";
import {
  kanbanBuscarTickets,
  kanbanConverterCard,
  kanbanTicket,
  kanbanVincularKanban,
  kanbanVincularLog,
  kanbanVincularNota,
  type Card,
  type Quadro,
  type Ticket,
  type VinculoTicket,
} from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { corCssDoAgente } from "../identidadeAgente";
import { CabecalhoTicket, type VistaTicket } from "./CabecalhoTicket";
import { BarraJira } from "./BarraJira";
import { EscolhaAnexar } from "./EscolhaAnexar";
import { LinhaDeCampos } from "./LinhaDeCampos";
import { ModalSkills } from "./ModalSkills";
import { PainelComentarios } from "./PainelComentarios";
import { PopoverCampos } from "./PopoverCampos";
import { PopoverCapa } from "./PopoverCapa";
import { PopoverDatas } from "./PopoverDatas";
import { PopoverEtiquetas } from "./PopoverEtiquetas";
import { PopoverMembros } from "./PopoverMembros";
import { PopoverVincular } from "./PopoverVincular";
import {
  LightboxAnexo,
  SecaoAnexos,
  anexarArquivos,
  type EstadoLightbox,
} from "./SecaoAnexos";
import { SecaoChecklist } from "./SecaoChecklist";
import { SecaoContextoRegras } from "./SecaoContextoRegras";
import { extrairImagensColadas } from "./descricaoImagens";
import { SecaoDescricao } from "./SecaoDescricao";
import { SecaoSkills } from "./SecaoSkills";
import { SecoesVinculos } from "./SecoesVinculos";
import { SeletorDeItem, type TipoSeletorItem } from "./SeletorDeItem";

type TipoPopover =
  | "etiquetas"
  | "datas"
  | "membros"
  | "campos"
  | "capa"
  | "anexar"
  | "vincular";

const POPOVERS_VALIDOS = new Set<string>([
  "etiquetas",
  "datas",
  "membros",
  "campos",
  "capa",
  "anexar",
  "vincular",
]);

function temArquivosNoDrag(e: DragEvent<HTMLDivElement>): boolean {
  return Array.from(e.dataTransfer?.types ?? []).includes("Files");
}

function encontrarCardNoQuadro(
  quadro: Quadro,
  alvo: string,
): { card: Card; coluna: string } | null {
  for (const col of quadro.columns) {
    for (const card of col.cards) {
      if (
        card.id === alvo ||
        card.ticketData?.filePath === alvo ||
        card.notePath === alvo
      ) {
        return { card, coluna: col.name };
      }
    }
  }
  for (const card of quadro.archived) {
    if (
      card.id === alvo ||
      card.ticketData?.filePath === alvo ||
      card.notePath === alvo
    ) {
      return { card, coluna: card.archivedFrom ?? quadro.columns[0]?.name ?? "" };
    }
  }
  return null;
}

function criarVistaInicial(quadro: Quadro, ticketAberto: string): VistaTicket {
  const encontrado = encontrarCardNoQuadro(quadro, ticketAberto);
  if (encontrado && !encontrado.card.isTicket) {
    return {
      ticket: null,
      caminhoQuadro: quadro.filePath,
      tituloQuadro: quadro.title,
      ehPrincipal: true,
      cardId: encontrado.card.id,
      cardTitle: encontrado.card.title,
      cardLegado: encontrado,
    };
  }
  return {
    ticket: encontrado?.card.ticketData ?? null,
    caminhoQuadro: quadro.filePath,
    tituloQuadro: quadro.title,
    ehPrincipal: true,
    cardId: encontrado?.card.id,
    cardTitle: encontrado?.card.title,
    cardKey: encontrado?.card.key,
  };
}

export interface PropsModalTicket {
  aoRegistrarAbrirCampo?: (fn: ((nome: string) => void) | null) => void;
}

/** Modal de duas colunas do ticket do Kanban, fiel ao `ticket-modal.ts` do plugin. */
export function ModalTicket({ aoRegistrarAbrirCampo }: PropsModalTicket) {
  const {
    quadro,
    editavel,
    caminho,
    recarregar,
    fecharTicket,
    ticketAberto,
    aoAbrirNota: aoAbrirNotaNoApp,
    aoAbrirNotaNoEditor,
    cardsAgenteAtivo,
  } = useKanban();

  const [pilha, setPilha] = useState<VistaTicket[]>(() =>
    ticketAberto ? [criarVistaInicial(quadro, ticketAberto)] : [],
  );
  const [carregando, setCarregando] = useState(false);
  const [erroCarga, setErroCarga] = useState<string | null>(null);
  const [convertendo, setConvertendo] = useState(false);

  // Estado compartilhado de rascunho da descrição para salvar ao fechar ou trocar de ticket.
  const [descEditando, setDescEditando] = useState(false);
  const [descRascunho, setDescRascunho] = useState<string | null>(null);
  const [checklistAberto, setChecklistAberto] = useState(false);
  const [pedidoFocoChecklist, setPedidoFocoChecklist] = useState(0);
  const [abaDireita, setAbaDireita] = useState<"comments" | "activity">("comments");

  // Camadas internas do modal (popovers, seletor, lightbox e drag de arquivos).
  const [popoverAtivo, setPopoverAtivo] = useState<TipoPopover | null>(null);
  const [skillsAberto, setSkillsAberto] = useState(false);
  const [seletorAberto, setSeletorAberto] = useState<{
    tipo: TipoSeletorItem;
    origem: "anexar" | "vincular";
  } | null>(null);
  const [lightbox, setLightbox] = useState<EstadoLightbox | null>(null);
  const [arrastandoArquivos, setArrastandoArquivos] = useState(false);

  // Estado do título na coluna esquerda e feedback discreto de salvamento.
  const [tituloInput, setTituloInput] = useState("");
  const [salvoRecente, setSalvoRecente] = useState(false);
  const timerSalvoRef = useRef<number | undefined>(undefined);
  const cancelandoTituloRef = useRef(false);
  const tituloTextareaRef = useRef<HTMLTextAreaElement>(null);

  const backdropRef = useRef<HTMLDivElement>(null);
  const modalRef = useRef<HTMLDivElement>(null);
  const leftColRef = useRef<HTMLDivElement>(null);
  const rightColRef = useRef<HTMLDivElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const dragDepthRef = useRef(0);
  const pressionouNoFundoRef = useRef(false);
  const quadroDoTicketRef = useRef(
    new Map<string, { caminhoQuadro: string; tituloQuadro?: string }>(),
  );
  const idRotuloTitulo = useId();

  const vistaAtual = pilha[pilha.length - 1] ?? null;
  const ticket = vistaAtual?.ticket ?? null;

  const tituloExibido = useMemo(() => {
    if (!vistaAtual || !ticket) return "";
    return (
      ticket.title ||
      (vistaAtual.ehPrincipal ? vistaAtual.cardTitle : "") ||
      ticket.fileTitle
    );
  }, [vistaAtual, ticket]);

  const registrarQuadroDoTicket = useCallback(
    (caminhoTicket: string, caminhoQuadro: string, tituloQuadro?: string) => {
      quadroDoTicketRef.current.set(caminhoTicket, { caminhoQuadro, tituloQuadro });
    },
    [],
  );

  // Registra o quadro conhecido do ticket atual.
  useEffect(() => {
    if (ticket && vistaAtual) {
      quadroDoTicketRef.current.set(ticket.filePath, {
        caminhoQuadro: vistaAtual.caminhoQuadro,
        tituloQuadro: vistaAtual.tituloQuadro,
      });
    }
  }, [ticket, vistaAtual]);

  // Reinicia a pilha quando um novo ticket é aberto no quadro.
  useEffect(() => {
    if (!ticketAberto) {
      setPilha([]);
      return;
    }
    const inicial = criarVistaInicial(quadro, ticketAberto);
    setPilha([inicial]);
    setDescEditando(false);
    setDescRascunho(null);
    setChecklistAberto(false);
    setPedidoFocoChecklist(0);
    setPopoverAtivo(null);
    setSkillsAberto(false);
    setSeletorAberto(null);
    setLightbox(null);
    setArrastandoArquivos(false);
    dragDepthRef.current = 0;
    setErroCarga(null);
    window.clearTimeout(timerSalvoRef.current);
    setSalvoRecente(false);

    if (inicial.cardLegado) {
      setCarregando(false);
      return;
    }

    const caminhoNota = inicial.ticket?.filePath ?? ticketAberto;
    let ativo = true;
    setCarregando(inicial.ticket === null);
    kanbanTicket(caminhoNota, caminho)
      .then((lido) => {
        if (!ativo) return;
        if (lido) {
          setPilha((atual) =>
            atual.length === 0
              ? atual
              : atual.map((v, i) => (i === 0 ? { ...v, ticket: lido } : v)),
          );
        } else if (inicial.ticket === null) {
          const ref = inicial.cardKey || inicial.cardTitle || caminhoNota;
          setErroCarga(
            `Não foi possível abrir o ticket ${ref}: o arquivo da nota não foi encontrado no cofre. Renomeie o card ou recrie-o.`,
          );
        }
      })
      .catch((err: unknown) => {
        if (!ativo) return;
        if (inicial.ticket === null) {
          setErroCarga(mensagemDeErro(err));
        }
      })
      .finally(() => {
        if (ativo) setCarregando(false);
      });

    return () => {
      ativo = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ticketAberto, caminho]);

  // Sincroniza o texto do campo título quando o ticket muda.
  useEffect(() => {
    setTituloInput(tituloExibido);
  }, [tituloExibido, ticket?.filePath]);

  const autoAjustarTitulo = useCallback(() => {
    const el = tituloTextareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    // scrollHeight não inclui a borda: sem somá-la o texto ficava cortado e deslocado (AIE-65).
    const borda = el.offsetHeight - el.clientHeight;
    el.style.height = `${Math.max(32, el.scrollHeight + borda)}px`;
  }, []);

  useLayoutEffect(() => {
    autoAjustarTitulo();
  }, [tituloInput, autoAjustarTitulo]);

  // Reajusta quando a largura da coluna muda (o título pode passar a quebrar em outra linha).
  useEffect(() => {
    const el = tituloTextareaRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    let larguraAnterior = el.clientWidth;
    const observador = new ResizeObserver(() => {
      if (el.clientWidth === larguraAnterior) return;
      larguraAnterior = el.clientWidth;
      autoAjustarTitulo();
    });
    observador.observe(el);
    return () => observador.disconnect();
  }, [autoAjustarTitulo, ticketAberto]);

  useEffect(() => () => window.clearTimeout(timerSalvoRef.current), []);

  const adotarTicket = useCallback((atualizado: Ticket) => {
    setPilha((atual) =>
      atual.map((v, idx) =>
        idx === atual.length - 1 ? { ...v, ticket: atualizado } : v,
      ),
    );
    window.clearTimeout(timerSalvoRef.current);
    setSalvoRecente(true);
    timerSalvoRef.current = window.setTimeout(() => setSalvoRecente(false), 1800);
  }, []);

  // Depois de desfazer ou refazer (Ctrl+Z), relê o ticket que está aberto no modal.
  const vistaAtualRef = useRef(vistaAtual);
  vistaAtualRef.current = vistaAtual;
  useEffect(() => {
    const contexto = contextoDoQuadro(caminho);
    return historicoApp.inscrever((resultado) => {
      if (resultado.contexto !== contexto) return;
      const vista = vistaAtualRef.current;
      if (!vista?.ticket) return;
      kanbanTicket(vista.ticket.filePath, vista.caminhoQuadro)
        .then((fresco) => {
          if (fresco) adotarTicket(fresco);
        })
        .catch(() => undefined);
    });
  }, [caminho, adotarTicket]);

  const abrirCampo = useCallback(
    (nome: string) => {
      if (!editavel || !vistaAtual?.ticket) return;
      if (nome === "skills") {
        setPopoverAtivo(null);
        setSeletorAberto(null);
        setLightbox(null);
        setSkillsAberto(true);
        return;
      }
      if (!POPOVERS_VALIDOS.has(nome)) return;
      setSkillsAberto(false);
      setSeletorAberto(null);
      setLightbox(null);
      setPopoverAtivo(nome as TipoPopover);
    },
    [editavel, vistaAtual?.ticket],
  );

  useEffect(() => {
    aoRegistrarAbrirCampo?.(abrirCampo);
    return () => aoRegistrarAbrirCampo?.(null);
  }, [aoRegistrarAbrirCampo, abrirCampo]);

  const enviarAnexos = useCallback(
    async (arquivos: readonly File[]) => {
      if (!editavel || !ticket || !vistaAtual || arquivos.length === 0) return;
      const ultimo = await anexarArquivos(
        ticket.filePath,
        vistaAtual.caminhoQuadro,
        arquivos,
      );
      if (ultimo) {
        const fresco = await kanbanTicket(ticket.filePath, vistaAtual.caminhoQuadro).catch(
          () => null,
        );
        adotarTicket(fresco ?? ultimo);
        await recarregar();
      }
    },
    [editavel, ticket, vistaAtual, adotarTicket, recarregar],
  );

  // Salva rascunho pendente da descrição antes de fechar ou navegar.
  const descarregarDescricao = useCallback(async () => {
    const atual = pilha[pilha.length - 1];
    if (editavel && atual?.ticket && descEditando && descRascunho !== null) {
      const limpo = descRascunho.trim();
      if (limpo !== (atual.ticket.description || "").trim()) {
        const salvo = await atualizarTicketComHistorico(
          atual.ticket,
          atual.caminhoQuadro,
          { descricao: limpo },
        );
        adotarTicket(salvo);
        await recarregar();
      }
    }
    setDescEditando(false);
    setDescRascunho(null);
  }, [pilha, editavel, descEditando, descRascunho, adotarTicket, recarregar]);

  const aoFecharModal = useCallback(async () => {
    try {
      await descarregarDescricao();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
    fecharTicket();
  }, [descarregarDescricao, fecharTicket]);

  const voltarNaPilha = useCallback(async () => {
    if (pilha.length <= 1) return;
    try {
      await descarregarDescricao();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }

    const anterior = pilha[pilha.length - 2];
    setPilha((atual) => atual.slice(0, -1));
    setChecklistAberto(false);
    setPedidoFocoChecklist(0);
    setPopoverAtivo(null);
    setSkillsAberto(false);
    setSeletorAberto(null);
    setLightbox(null);
    if (leftColRef.current) leftColRef.current.scrollTop = 0;
    if (rightColRef.current) rightColRef.current.scrollTop = 0;

    if (anterior?.ticket) {
      try {
        const atualizado = await kanbanTicket(
          anterior.ticket.filePath,
          anterior.caminhoQuadro,
        );
        if (atualizado) {
          setPilha((atual) =>
            atual.map((v, i) =>
              i === atual.length - 1 ? { ...v, ticket: atualizado } : v,
            ),
          );
        }
        await recarregar();
      } catch {
        // Mantém a cópia anterior em memória caso falhe a releitura.
      }
    }
  }, [pilha, descarregarDescricao, recarregar]);

  const abrirNotaEmMarkdown = useCallback(
    async (caminhoNota: string) => {
      try {
        await descarregarDescricao();
      } catch (err) {
        avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
      }
      fecharTicket();
      aoAbrirNotaNoEditor(caminhoNota, undefined, true);
    },
    [descarregarDescricao, fecharTicket, aoAbrirNotaNoEditor],
  );

  const abrirVinculoNoApp = useCallback(
    async (caminhoDestino: string, destino?: DestinoNota) => {
      try {
        await descarregarDescricao();
      } catch (err) {
        avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
      }
      fecharTicket();
      aoAbrirNotaNoApp(caminhoDestino, destino, true);
    },
    [descarregarDescricao, fecharTicket, aoAbrirNotaNoApp],
  );

  const abrirTicketVinculado = useCallback(
    async (vinculo: VinculoTicket) => {
      const caminhoDestino = vinculo.targetPath;
      if (!caminhoDestino) {
        avisar("Não foi possível abrir o ticket vinculado.", { tipo: "erro" });
        return;
      }

      let onde = quadroDoTicketRef.current.get(caminhoDestino);
      if (!onde) {
        try {
          const consulta = vinculo.targetKey || vinculo.targetTitle || vinculo.target;
          const resultados = await kanbanBuscarTickets(consulta, 25);
          const encontrado = resultados.find((r) => r.filePath === caminhoDestino);
          if (encontrado) {
            onde = {
              caminhoQuadro: encontrado.boardPath,
              tituloQuadro: encontrado.boardTitle,
            };
            quadroDoTicketRef.current.set(caminhoDestino, onde);
          }
        } catch {
          // Segue para abertura direta da nota no editor caso a busca falhe.
        }
      }

      if (!onde || !onde.caminhoQuadro) {
        await abrirVinculoNoApp(caminhoDestino);
        return;
      }

      try {
        const alvo = await kanbanTicket(caminhoDestino, onde.caminhoQuadro);
        if (!alvo) {
          avisar("Não foi possível abrir o ticket vinculado.", { tipo: "erro" });
          return;
        }
        await descarregarDescricao();
        setPilha((atual) => [
          ...atual,
          {
            ticket: alvo,
            caminhoQuadro: onde.caminhoQuadro,
            tituloQuadro: onde.tituloQuadro,
            ehPrincipal: false,
          },
        ]);
        setChecklistAberto(false);
        setPedidoFocoChecklist(0);
        setPopoverAtivo(null);
        setSkillsAberto(false);
        setSeletorAberto(null);
        setLightbox(null);
        if (leftColRef.current) leftColRef.current.scrollTop = 0;
        if (rightColRef.current) rightColRef.current.scrollTop = 0;
      } catch (err) {
        avisar(`Não foi possível abrir o ticket vinculado: ${mensagemDeErro(err)}`, {
          tipo: "erro",
        });
      }
    },
    [abrirVinculoNoApp, descarregarDescricao],
  );

  const aoAposExcluirDoQuadro = useCallback(async () => {
    if (pilha.length <= 1) {
      fecharTicket();
    } else {
      await voltarNaPilha();
    }
  }, [pilha.length, fecharTicket, voltarNaPilha]);

  const aberto = Boolean(ticketAberto && vistaAtual);
  const aoFecharModalRef = useRef(aoFecharModal);
  aoFecharModalRef.current = aoFecharModal;

  // Gerenciamento de foco, bloqueio de atalhos globais da casca e pilha de Esc.
  useEffect(() => {
    if (!aberto) return;
    const anterior =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    modalRef.current?.focus({ preventScroll: true });

    function aoTeclarCaptura(e: KeyboardEvent) {
      // Se um diálogo/modal nativo da casca (ex.: confirmar) estiver aberto por cima, ele comanda.
      if (document.querySelector(".fundo-modal")) return;

      if (atalhoGlobalBloqueado(e, false)) {
        e.preventDefault();
        e.stopPropagation();
        return;
      }

      // Quando um popover ou seletor está aberto, ele gerencia o próprio Tab.
      if (
        modalRef.current?.querySelector(
          ".ai-kanban-popover-overlay, .ai-kanban-pick-overlay, .ai-kanban-lightbox",
        )
      ) {
        return;
      }

      if (
        e.key === "Tab" &&
        !e.ctrlKey &&
        !e.altKey &&
        !e.metaKey &&
        modalRef.current &&
        !document.querySelector(".menu-suspenso")
      ) {
        const focaveis = Array.from(
          modalRef.current.querySelectorAll<HTMLElement>(SELETOR_FOCAVEL),
        ).filter((el) => !el.hasAttribute("hidden") && el.getClientRects().length > 0);
        const atual = focaveis.indexOf(document.activeElement as HTMLElement);
        const destino = destinoDoTab(focaveis.length, atual, e.shiftKey);
        if (destino !== null) {
          e.preventDefault();
          (focaveis[destino] ?? modalRef.current).focus();
        }
      }
    }

    function aoTeclarEsc(e: KeyboardEvent) {
      if (e.key !== "Escape" || e.defaultPrevented || e.isComposing) return;
      if (document.querySelector(".fundo-modal, .menu-suspenso")) return;
      if (
        modalRef.current?.querySelector(
          ".ai-kanban-popover-overlay, .ai-kanban-pick-overlay, .ai-kanban-lightbox",
        )
      ) {
        return;
      }
      void aoFecharModalRef.current();
    }

    document.addEventListener("keydown", aoTeclarCaptura, true);
    window.addEventListener("keydown", aoTeclarEsc);
    return () => {
      document.removeEventListener("keydown", aoTeclarCaptura, true);
      window.removeEventListener("keydown", aoTeclarEsc);
      if (anterior && anterior.isConnected) anterior.focus();
    };
  }, [aberto]);

  // Colar arquivos (imagens da área de transferência) diretamente no ticket.
  useEffect(() => {
    function aoColar(e: ClipboardEvent) {
      if (!editavel || !ticket) return;
      if (document.querySelector(".fundo-modal, .menu-suspenso")) return;
      const alvo = e.target instanceof Node ? e.target : null;
      if (!alvo || !(backdropRef.current?.contains(alvo) || alvo === document.body)) {
        return;
      }
      const arquivosDiretos = Array.from(e.clipboardData?.files ?? []);
      const arquivos =
        arquivosDiretos.length > 0
          ? arquivosDiretos
          : extrairImagensColadas(e.clipboardData);
      if (arquivos.length === 0) return;
      e.preventDefault();
      e.stopPropagation();
      void enviarAnexos(arquivos);
    }

    document.addEventListener("paste", aoColar, true);
    return () => document.removeEventListener("paste", aoColar, true);
  }, [editavel, ticket, enviarAnexos]);

  async function alternarConclusao() {
    if (!editavel || !ticket || !vistaAtual) return;
    const concluido = Boolean(ticket.dates?.completed);
    try {
      const atualizado = await atualizarTicketComHistorico(
        ticket,
        vistaAtual.caminhoQuadro,
        { concluido: !concluido },
      );
      adotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function salvarTitulo() {
    if (!editavel || !ticket || !vistaAtual) return;
    if (cancelandoTituloRef.current) {
      cancelandoTituloRef.current = false;
      return;
    }
    const limpo = tituloInput.replace(/\r?\n/g, " ").trim();
    if (!limpo || limpo === tituloExibido) {
      setTituloInput(tituloExibido);
      return;
    }
    try {
      const atualizado = await atualizarTicketComHistorico(
        ticket,
        vistaAtual.caminhoQuadro,
        { titulo: limpo },
      );
      adotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      setTituloInput(tituloExibido);
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function converterCardLegado() {
    if (!editavel || !vistaAtual?.cardLegado || convertendo) return;
    setConvertendo(true);
    try {
      const { card, coluna } = vistaAtual.cardLegado;
      const novoTicket = await kanbanConverterCard(
        vistaAtual.caminhoQuadro,
        coluna,
        card.title,
      );
      setPilha((atual) =>
        atual.map((v, idx) =>
          idx === atual.length - 1
            ? {
                ...v,
                ticket: novoTicket,
                cardKey: novoTicket.key,
                cardTitle: novoTicket.title ?? card.title,
                cardLegado: undefined,
              }
            : v,
        ),
      );
      avisar("Card convertido em ticket.", { tipo: "sucesso" });
      await recarregar();
    } catch (err) {
      avisar(`Erro ao converter: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setConvertendo(false);
    }
  }

  const caminhosExcluidosSeletor = useMemo(() => {
    if (!ticket || !seletorAberto) return new Set<string>();
    if (seletorAberto.tipo === "nota") {
      const links = (ticket.notes ?? [])
        .map((n) => n.path)
        .filter((p): p is string => Boolean(p));
      return new Set<string>([ticket.filePath, ...links]);
    }
    if (seletorAberto.tipo === "kanban") {
      const links = (ticket.kanbans ?? [])
        .map((k) => k.path)
        .filter((p): p is string => Boolean(p));
      return new Set<string>(links);
    }
    const links = (ticket.logs ?? [])
      .map((l) => l.path)
      .filter((p): p is string => Boolean(p));
    return new Set<string>([ticket.filePath, ...links]);
  }, [ticket, seletorAberto]);

  async function escolherDoSeletor(caminhoItem: string) {
    if (!ticket || !vistaAtual || !seletorAberto) return;
    const tipo = seletorAberto.tipo;
    try {
      let atualizado: Ticket;
      if (tipo === "nota") {
        atualizado = await kanbanVincularNota(ticket.filePath, caminhoItem);
      } else if (tipo === "kanban") {
        atualizado = await kanbanVincularKanban(ticket.filePath, caminhoItem);
      } else {
        atualizado = await kanbanVincularLog(ticket.filePath, caminhoItem);
      }
      const fresco = await kanbanTicket(ticket.filePath, vistaAtual.caminhoQuadro).catch(
        () => null,
      );
      adotarTicket(fresco ?? atualizado);
      await recarregar();
      setSeletorAberto(null);
      setPopoverAtivo(null);
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  const aoFecharModalSkills = useCallback(async () => {
    setSkillsAberto(false);
    if (!vistaAtual?.ticket) return;
    try {
      const fresco = await kanbanTicket(vistaAtual.ticket.filePath, vistaAtual.caminhoQuadro);
      if (fresco) adotarTicket(fresco);
    } catch {
      // Mantém a cópia já adotada em memória caso a releitura falhe.
    }
    await recarregar();
  }, [vistaAtual, adotarTicket, recarregar]);

  if (!ticketAberto || !vistaAtual) return null;

  const colunas = quadro.columns.map((c) => c.name);
  const concluido = Boolean(ticket?.dates?.completed);
  const rotuloConcluir = concluido ? "Marcar como não concluído" : "Marcar como concluído";
  const estadoAgenteModal = vistaAtual.cardId
    ? cardsAgenteAtivo?.get(vistaAtual.cardId)
    : undefined;
  const editandoPorAgente = estadoAgenteModal?.modo === "editando";

  function aoPressionarFundo(e: MouseEvent<HTMLDivElement>) {
    pressionouNoFundoRef.current = e.target === e.currentTarget;
  }

  function aoClicarFundo(e: MouseEvent<HTMLDivElement>) {
    if (pressionouNoFundoRef.current && e.target === e.currentTarget) {
      void aoFecharModal();
    }
    pressionouNoFundoRef.current = false;
  }

  function aoDragEnter(e: DragEvent<HTMLDivElement>) {
    if (!editavel || !ticket || !temArquivosNoDrag(e)) return;
    e.preventDefault();
    dragDepthRef.current += 1;
    setArrastandoArquivos(true);
  }

  function aoDragOver(e: DragEvent<HTMLDivElement>) {
    if (!editavel || !ticket || !temArquivosNoDrag(e)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
  }

  function aoDragLeave(e: DragEvent<HTMLDivElement>) {
    if (!editavel || !ticket || !temArquivosNoDrag(e)) return;
    dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
    if (dragDepthRef.current === 0) {
      setArrastandoArquivos(false);
    }
  }

  function aoDrop(e: DragEvent<HTMLDivElement>) {
    if (!editavel || !ticket || !temArquivosNoDrag(e)) return;
    e.preventDefault();
    e.stopPropagation();
    dragDepthRef.current = 0;
    setArrastandoArquivos(false);
    const arquivos = Array.from(e.dataTransfer?.files ?? []);
    void enviarAnexos(arquivos);
  }

  return (
    <div
      ref={backdropRef}
      className={`ai-kanban-modal-layer ai-kanban-modal-backdrop${
        arrastandoArquivos ? " is-dragging-files" : ""
      }`}
      onMouseDown={aoPressionarFundo}
      onClick={aoClicarFundo}
      onDragEnter={aoDragEnter}
      onDragOver={aoDragOver}
      onDragLeave={aoDragLeave}
      onDrop={aoDrop}
    >
      <div
        ref={modalRef}
        className={`ai-kanban-modal${editandoPorAgente ? " is-agente-editando" : ""}`}
        style={
          editandoPorAgente && estadoAgenteModal
            ? ({ "--kanban-agente-cor": corCssDoAgente(estadoAgenteModal.agente) } as CSSProperties)
            : undefined
        }
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={tituloExibido || vistaAtual.cardTitle || "Ticket"}
      >
        {ticket?.coverColor && (
          <div
            className="ai-kanban-modal-cover-banner"
            style={{ "--kanban-dyn-color": ticket.coverColor } as CSSProperties}
          />
        )}

        <CabecalhoTicket
          vista={vistaAtual}
          colunas={colunas}
          podeVoltar={pilha.length > 1}
          salvoRecente={salvoRecente}
          aoVoltar={() => void voltarNaPilha()}
          aoFechar={() => void aoFecharModal()}
          aoAdotarTicket={adotarTicket}
          aoAbrirNota={abrirNotaEmMarkdown}
          aoAposExcluirDoQuadro={aoAposExcluirDoQuadro}
        />

        {vistaAtual.cardLegado ? (
          <div className="ai-kanban-legacy-banner">
            <h3>{vistaAtual.cardLegado.card.title}</h3>
            <p className="ai-kanban-feed-time">
              Este é um card de texto simples do Kanban legado. Converta-o em um ticket com
              nota para habilitar chave única, descrição, checklist, etiquetas, prazos e
              comentários.
            </p>
            {editavel && (
              <button
                type="button"
                className="ai-kanban-btn-primary"
                disabled={convertendo}
                onClick={() => void converterCardLegado()}
              >
                Converter em ticket com nota
              </button>
            )}
          </div>
        ) : carregando && !ticket ? (
          <div className="ai-kanban-carregando">
            <p className="legenda">Carregando ticket...</p>
          </div>
        ) : erroCarga && !ticket ? (
          <div className="ai-kanban-error" role="alert">
            <div className="ai-kanban-error-title">Erro ao abrir o ticket</div>
            <p>{erroCarga}</p>
          </div>
        ) : ticket ? (
          <>
            <input
              ref={fileInputRef}
              type="file"
              multiple
              tabIndex={-1}
              aria-hidden="true"
              className="ai-kanban-hidden-input"
              onChange={(e) => {
                const arquivos = Array.from(e.currentTarget.files ?? []);
                e.currentTarget.value = "";
                void enviarAnexos(arquivos);
              }}
            />

            <div className="ai-kanban-modal-body">
              <div ref={leftColRef} className="ai-kanban-modal-left">
                <div className="ai-kanban-modal-title-row">
                  <button
                    type="button"
                    className={`ai-kanban-modal-title-circle${concluido ? " is-completed" : ""}`}
                    aria-label={rotuloConcluir}
                    aria-pressed={concluido}
                    title={rotuloConcluir}
                    disabled={!editavel}
                    onClick={() => void alternarConclusao()}
                  >
                    {concluido && <Check size={14} strokeWidth={3} aria-hidden />}
                  </button>

                  <span className="ai-kanban-sr-only" id={idRotuloTitulo}>
                    Título do ticket
                  </span>
                  <textarea
                    ref={tituloTextareaRef}
                    className="ai-kanban-modal-title-input"
                    rows={1}
                    spellCheck={false}
                    aria-labelledby={idRotuloTitulo}
                    readOnly={!editavel}
                    value={tituloInput}
                    onChange={(e) => setTituloInput(e.target.value)}
                    onBlur={() => void salvarTitulo()}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        e.currentTarget.blur();
                      } else if (e.key === "Escape") {
                        e.stopPropagation();
                        cancelandoTituloRef.current = true;
                        setTituloInput(tituloExibido);
                        e.currentTarget.blur();
                      }
                    }}
                  />
                </div>

                <BarraJira
                  ticket={ticket}
                  caminhoQuadro={vistaAtual.caminhoQuadro}
                  aoLimparRascunhoDescricao={() => {
                    setDescEditando(false);
                    setDescRascunho(null);
                  }}
                  aoAdotarTicket={adotarTicket}
                />

                <LinhaDeCampos
                  ticket={ticket}
                  caminhoQuadro={vistaAtual.caminhoQuadro}
                  aoAdotarTicket={adotarTicket}
                  aoAbrirChecklist={() => {
                    setChecklistAberto(true);
                    setPedidoFocoChecklist((n) => n + 1);
                  }}
                />

                <SecaoDescricao
                  ticket={ticket}
                  caminhoQuadro={vistaAtual.caminhoQuadro}
                  editando={descEditando}
                  rascunho={descRascunho}
                  aoIniciarEdicao={(inicial) => {
                    setDescEditando(true);
                    setDescRascunho(inicial);
                  }}
                  aoMudarRascunho={setDescRascunho}
                  aoEncerrarEdicao={() => {
                    setDescEditando(false);
                    setDescRascunho(null);
                  }}
                  aoAdotarTicket={adotarTicket}
                  aoAbrirNota={(c, destino) => void abrirVinculoNoApp(c, destino)}
                />

                <SecaoContextoRegras
                  ticket={ticket}
                  caminhoQuadro={vistaAtual.caminhoQuadro}
                  aoAdotarTicket={adotarTicket}
                />

                <SecaoChecklist
                  ticket={ticket}
                  aberta={checklistAberto}
                  pedidoFocoAdicionar={pedidoFocoChecklist}
                  aoFecharSecao={() => setChecklistAberto(false)}
                  aoAdotarTicket={adotarTicket}
                />

                <SecaoAnexos
                  ticket={ticket}
                  caminhoQuadro={vistaAtual.caminhoQuadro}
                  aoAdotarTicket={adotarTicket}
                  aoAbrirLightbox={setLightbox}
                />

                <SecoesVinculos
                  ticket={ticket}
                  caminhoQuadro={vistaAtual.caminhoQuadro}
                  aoAdotarTicket={adotarTicket}
                  aoAbrirTicketVinculado={(v) => void abrirTicketVinculado(v)}
                  aoAbrirVinculoNota={(c) => void abrirVinculoNoApp(c)}
                />

                <SecaoSkills
                  ticket={ticket}
                  caminhoQuadro={vistaAtual.caminhoQuadro}
                  aoAdotarTicket={adotarTicket}
                />
              </div>

              <div ref={rightColRef} className="ai-kanban-modal-right">
                <PainelComentarios
                  ticket={ticket}
                  abaAtiva={abaDireita}
                  aoMudarAba={setAbaDireita}
                  aoAdotarTicket={adotarTicket}
                  aoAbrirNota={(c, destino) => void abrirVinculoNoApp(c, destino)}
                />
              </div>
            </div>

            {popoverAtivo === "etiquetas" && (
              <PopoverEtiquetas
                ticket={ticket}
                caminhoQuadro={vistaAtual.caminhoQuadro}
                aoAdotarTicket={adotarTicket}
                aoFechar={() => setPopoverAtivo(null)}
              />
            )}

            {popoverAtivo === "datas" && (
              <PopoverDatas
                ticket={ticket}
                caminhoQuadro={vistaAtual.caminhoQuadro}
                aoAdotarTicket={adotarTicket}
                aoFechar={() => setPopoverAtivo(null)}
              />
            )}

            {popoverAtivo === "membros" && (
              <PopoverMembros
                ticket={ticket}
                caminhoQuadro={vistaAtual.caminhoQuadro}
                aoAdotarTicket={adotarTicket}
                aoFechar={() => setPopoverAtivo(null)}
              />
            )}

            {popoverAtivo === "campos" && (
              <PopoverCampos
                ticket={ticket}
                caminhoQuadro={vistaAtual.caminhoQuadro}
                aoAdotarTicket={adotarTicket}
                aoFechar={() => setPopoverAtivo(null)}
              />
            )}

            {popoverAtivo === "capa" && (
              <PopoverCapa
                ticket={ticket}
                caminhoQuadro={vistaAtual.caminhoQuadro}
                aoAdotarTicket={adotarTicket}
                aoFechar={() => setPopoverAtivo(null)}
              />
            )}

            {popoverAtivo === "anexar" && (
              <EscolhaAnexar
                aoEscolherArquivo={() => fileInputRef.current?.click()}
                aoEscolherNota={() => {
                  setPopoverAtivo(null);
                  setSeletorAberto({ tipo: "nota", origem: "anexar" });
                }}
                aoEscolherKanban={() => {
                  setPopoverAtivo(null);
                  setSeletorAberto({ tipo: "kanban", origem: "anexar" });
                }}
                aoEscolherLog={() => {
                  setPopoverAtivo(null);
                  setSeletorAberto({ tipo: "log", origem: "anexar" });
                }}
                aoFechar={() => setPopoverAtivo(null)}
              />
            )}

            {popoverAtivo === "vincular" && (
              <PopoverVincular
                ticket={ticket}
                caminhoQuadro={vistaAtual.caminhoQuadro}
                seletorAberto={seletorAberto !== null}
                aoAdotarTicket={adotarTicket}
                aoAbrirSeletor={(tipo) => setSeletorAberto({ tipo, origem: "vincular" })}
                aoRegistrarQuadro={registrarQuadroDoTicket}
                aoFechar={() => setPopoverAtivo(null)}
              />
            )}

            {skillsAberto && (
              <ModalSkills
                ticket={ticket}
                tituloCard={vistaAtual.ehPrincipal ? vistaAtual.cardTitle : undefined}
                aoAdotarTicket={adotarTicket}
                aoFechar={() => void aoFecharModalSkills()}
              />
            )}

            {seletorAberto && (
              <SeletorDeItem
                tipo={seletorAberto.tipo}
                caminhosExcluidos={caminhosExcluidosSeletor}
                aoEscolher={escolherDoSeletor}
                aoFechar={() => setSeletorAberto(null)}
              />
            )}

            {lightbox && (
              <LightboxAnexo estado={lightbox} aoFechar={() => setLightbox(null)} />
            )}

            <div className="ai-kanban-drop-overlay" aria-hidden={!arrastandoArquivos}>
              <div className="ai-kanban-drop-icon">
                <Paperclip size={32} strokeWidth={1.75} aria-hidden />
              </div>
              <div className="ai-kanban-drop-text">Solte para anexar ao ticket</div>
            </div>
          </>
        ) : null}
      </div>
    </div>
  );
}
