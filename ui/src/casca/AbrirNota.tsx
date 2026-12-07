// Seletor rápido (Ctrl+O): busca notas (.md), canvas (.canvas) e bases (.base)
// pelo nome no índice do cofre e abre o item escolhido numa aba. Consulta vazia
// lista primeiro os recentes; sem nota .md igual à consulta, oferece criar uma nota.
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { File, FilePlus, FileText, LayoutDashboard, Search, SquareKanban, Table } from "lucide-react";
import { mensagemDeErro } from "../api";
import { Modal } from "../componentes/Modal";
import { notaCriar, type SugestaoNota } from "../editor/apiNotas";
import { kanbanQuadros } from "../telas/kanban/apiKanban";
import { normalizarCaminho } from "../telas/kanban/quadrosConhecidos";
import { caminhoDeNotaValido, nomeDaNota } from "./modulos";

/** Atraso entre a digitação e a busca. */
const ATRASO_BUSCA_MS = 80;
/** Máximo de resultados pedidos ao índice. */
const LIMITE_RESULTADOS = 30;
/** Extensões abertas pelo seletor rápido que dispensam o prefixo de caminho no nome. */
const EXTENSOES_ABERTURA = new Set(["md", "canvas", "base"]);

/** Item da lista: um arquivo existente ou a opção de criar uma nota nova. */
export type ItemLista = { tipo: "nota"; sugestao: SugestaoNota } | { tipo: "criar"; consulta: string };

/** Extensão em minúsculas, sem o ponto ("" se não houver). */
export function extensaoDoArquivo(caminho: string): string {
  const segmento = caminho.slice(caminho.lastIndexOf("/") + 1);
  const ponto = segmento.lastIndexOf(".");
  return ponto <= 0 ? "" : segmento.slice(ponto + 1).toLowerCase();
}

/** Último segmento sem a extensão conhecida (.md, .canvas ou .base). */
export function nomeParaExibir(caminho: string): string {
  const segmento = caminho.slice(caminho.lastIndexOf("/") + 1);
  const ext = extensaoDoArquivo(segmento);
  if (ext !== "" && EXTENSOES_ABERTURA.has(ext)) {
    return segmento.slice(0, -(ext.length + 1));
  }
  return segmento;
}

/** Sugestão montada a partir do caminho de um item recente. */
export function sugestaoDoRecente(caminho: string): SugestaoNota {
  const corte = caminho.lastIndexOf("/");
  return {
    caminho,
    nome: nomeParaExibir(caminho),
    pasta: corte === -1 ? "" : caminho.slice(0, corte),
    alias: null,
  };
}

/** Caminho da nota a criar: consulta aparada, "\" vira "/" e ".md" se faltar. */
export function caminhoParaCriar(consulta: string): string {
  const base = consulta.trim().replace(/\\/g, "/");
  return base.toLowerCase().endsWith(".md") ? base : `${base}.md`;
}

/** Monta a lista exibida no seletor rápido (recentes, resultados e opção de criar nota .md). */
export function montarItensBusca({
  consulta,
  consultaRespondida,
  recentes,
  resultados,
}: {
  consulta: string;
  consultaRespondida: string | null;
  recentes: string[];
  resultados: SugestaoNota[];
}): ItemLista[] {
  const consultaAparada = consulta.trim();
  if (consultaAparada === "") {
    const vistos = new Set(recentes);
    const lista: ItemLista[] = recentes.map((caminho) => ({
      tipo: "nota",
      sugestao: sugestaoDoRecente(caminho),
    }));
    for (const sugestao of resultados) {
      if (!vistos.has(sugestao.caminho)) lista.push({ tipo: "nota", sugestao });
    }
    return lista;
  }
  const lista: ItemLista[] = resultados.map((sugestao) => ({ tipo: "nota", sugestao }));
  if (consultaRespondida === consulta) {
    const normalizada = consultaAparada.replace(/\\/g, "/");
    const extConsulta = extensaoDoArquivo(normalizada);
    const consultaDeOutroTipo =
      extConsulta === "canvas" ||
      extConsulta === "base" ||
      /^\.(canvas|base)$/i.test(normalizada);
    if (!consultaDeOutroTipo) {
      const procurado = nomeDaNota(normalizada).toLowerCase();
      const existeNotaMd = resultados.some(
        (s) => extensaoDoArquivo(s.caminho) === "md" && s.nome.toLowerCase() === procurado,
      );
      if (!existeNotaMd) lista.push({ tipo: "criar", consulta: consultaAparada });
    }
  }
  return lista;
}

/** Ícone do arquivo na lista do seletor rápido. */
function IconeResultado({ extensao, ehKanban }: { extensao: string; ehKanban: boolean }) {
  if (extensao === "canvas") return <LayoutDashboard aria-hidden className="icone-sm" />;
  if (extensao === "base") return <Table aria-hidden className="icone-sm" />;
  if (extensao === "md") {
    return ehKanban ? (
      <SquareKanban aria-hidden className="icone-sm arvore-icone-kanban" />
    ) : (
      <FileText aria-hidden className="icone-sm" />
    );
  }
  return <File aria-hidden className="icone-sm" />;
}

/** Modal de busca e abertura de notas. */
export function AbrirNota({
  recentes,
  aoEscolher,
  aoFechar,
}: {
  /** Caminhos das notas abertas por último, a mais recente primeiro. */
  recentes: string[];
  aoEscolher: (caminho: string, novaAba?: boolean) => void;
  aoFechar: () => void;
}) {
  const [consulta, setConsulta] = useState("");
  const [resultados, setResultados] = useState<SugestaoNota[]>([]);
  const [quadros, setQuadros] = useState<ReadonlySet<string>>(() => new Set());
  // Consulta a que os resultados atuais respondem.
  const [consultaRespondida, setConsultaRespondida] = useState<string | null>(null);
  const [selecionado, setSelecionado] = useState(0);
  const [erro, setErro] = useState<string | null>(null);
  const [erroCriar, setErroCriar] = useState<string | null>(null);
  const [criando, setCriando] = useState(false);
  const [respondido, setRespondido] = useState(false);
  // Cada busca ganha um número; só a resposta da última é aplicada.
  const contador = useRef(0);
  const listaRef = useRef<HTMLUListElement>(null);
  const idLista = useId();

  // Lista os quadros Kanban para destacar notas que são quadros.
  useEffect(() => {
    let ativo = true;
    kanbanQuadros()
      .then((lista) => {
        if (ativo) setQuadros(new Set(lista.quadros.map((q) => normalizarCaminho(q.filePath))));
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
    };
  }, []);

  // Busca a cada mudança da consulta, com um pequeno atraso.
  useEffect(() => {
    contador.current += 1;
    const pedido = contador.current;
    const espera = window.setTimeout(() => {
      invoke<SugestaoNota[]>("notas_sugerir", {
        consulta,
        limite: LIMITE_RESULTADOS,
        incluirOutros: true,
      })
        .then((lista) => {
          if (pedido !== contador.current) return;
          setResultados(lista);
          setConsultaRespondida(consulta);
          setSelecionado(0);
          setErro(null);
          setRespondido(true);
        })
        .catch((e: unknown) => {
          if (pedido !== contador.current) return;
          setResultados([]);
          setConsultaRespondida(consulta);
          setSelecionado(0);
          setErro(mensagemDeErro(e));
          setRespondido(true);
        });
    }, ATRASO_BUSCA_MS);
    return () => window.clearTimeout(espera);
  }, [consulta]);

  // Descarta respostas que chegarem depois de o modal fechar.
  useEffect(() => {
    const atual = contador;
    return () => {
      atual.current += 1;
    };
  }, []);

  const consultaAparada = consulta.trim();

  const itens = useMemo<ItemLista[]>(
    () =>
      montarItensBusca({
        consulta,
        consultaRespondida,
        recentes,
        resultados,
      }),
    [consulta, consultaRespondida, recentes, resultados],
  );

  const totalNotas = itens.filter((i) => i.tipo === "nota").length;

  // Mantém o item selecionado à vista.
  useEffect(() => {
    const item = listaRef.current?.children.item(selecionado);
    item?.scrollIntoView({ block: "nearest" });
  }, [selecionado, itens]);

  /** Cria a nota com o nome digitado e a abre. */
  async function criar(novaAba = false) {
    if (consultaAparada === "" || criando) return;
    const caminho = caminhoParaCriar(consulta);
    if (!caminhoDeNotaValido(caminho)) {
      setErroCriar("Nome de nota inválido.");
      return;
    }
    setCriando(true);
    setErroCriar(null);
    try {
      const nota = await notaCriar(caminho, "");
      aoEscolher(nota.caminho, novaAba);
      aoFechar();
    } catch (e: unknown) {
      setErroCriar(mensagemDeErro(e));
      setCriando(false);
    }
  }

  function escolher(item: ItemLista | undefined, novaAba = false) {
    if (!item) return;
    if (item.tipo === "criar") {
      void criar(novaAba);
      return;
    }
    aoEscolher(item.sugestao.caminho, novaAba);
    aoFechar();
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>) {
    if (evento.key === "ArrowDown") {
      evento.preventDefault();
      setSelecionado((i) => Math.min(i + 1, Math.max(itens.length - 1, 0)));
    } else if (evento.key === "ArrowUp") {
      evento.preventDefault();
      setSelecionado((i) => Math.max(i - 1, 0));
    } else if (evento.key === "Enter") {
      evento.preventDefault();
      const novaAba = evento.ctrlKey || evento.metaKey;
      if (evento.shiftKey) void criar(novaAba);
      else escolher(itens[selecionado], novaAba);
    }
  }

  const idOpcao = (indice: number) => `${idLista}-${indice}`;
  const mensagemErro = erroCriar ?? erro;

  return (
    <Modal
      rotulo="Abrir nota ou arquivo"
      aoFechar={aoFechar}
      topo
      fecharNoFundo
      permitirPaletas
      classeModal="modal-busca-nota"
    >
      <div onKeyDown={aoTeclar} className="busca-nota-conteudo">
        <div className="busca-nota-campo">
          <Search aria-hidden />
          <input
            type="text"
            className="campo"
            autoFocus
            aria-label="Buscar nota, canvas ou base por nome"
            placeholder="Buscar nota, canvas ou base por nome"
            aria-controls={idLista}
            aria-activedescendant={itens.length > 0 ? idOpcao(selecionado) : undefined}
            value={consulta}
            onChange={(e) => {
              setConsulta(e.target.value);
              setErroCriar(null);
            }}
          />
        </div>
        {mensagemErro !== null ? (
          <p className="legenda busca-nota-aviso" role="alert">
            {mensagemErro}
          </p>
        ) : respondido && totalNotas === 0 ? (
          <p className="legenda busca-nota-aviso">Nenhum arquivo encontrado.</p>
        ) : null}
        <ul id={idLista} className="lista-busca-nota" role="listbox" aria-label="Arquivos encontrados" ref={listaRef}>
          {itens.map((item, indice) => {
            if (item.tipo === "criar") {
              return (
                <li
                  key="criar-nota"
                  id={idOpcao(indice)}
                  role="option"
                  aria-selected={indice === selecionado}
                  className="item-busca-nota item-criar-nota"
                  onMouseDown={(e) => e.preventDefault()}
                  onMouseMove={() => setSelecionado(indice)}
                  onClick={() => escolher(item)}
                  onAuxClick={(e) => {
                    if (e.button === 1) {
                      e.preventDefault();
                      escolher(item, true);
                    }
                  }}
                >
                  <FilePlus aria-hidden className="icone-sm" />
                  <strong className="item-busca-nome">Criar nota “{item.consulta}”</strong>
                </li>
              );
            }
            const { sugestao } = item;
            const extensao = extensaoDoArquivo(sugestao.caminho);
            const ehKanban = extensao === "md" && quadros.has(normalizarCaminho(sugestao.caminho));
            const mostrarExtensao = extensao !== "" && extensao !== "md";
            return (
              <li
                key={sugestao.caminho}
                id={idOpcao(indice)}
                role="option"
                aria-selected={indice === selecionado}
                className="item-busca-nota"
                title={sugestao.caminho}
                onMouseDown={(e) => e.preventDefault()}
                onMouseMove={() => setSelecionado(indice)}
                onClick={() => escolher(item)}
                onAuxClick={(e) => {
                  if (e.button === 1) {
                    e.preventDefault();
                    escolher(item, true);
                  }
                }}
              >
                <IconeResultado extensao={extensao} ehKanban={ehKanban} />
                <strong className="item-busca-nome">{sugestao.nome}</strong>
                {ehKanban && <span className="arvore-selo-tipo arvore-selo-kanban">KANBAN</span>}
                {mostrarExtensao && <span className="tag">.{extensao}</span>}
                {sugestao.alias !== null && <span className="item-busca-esmaecido">({sugestao.alias})</span>}
                {sugestao.pasta !== "" && <span className="item-busca-esmaecido item-busca-pasta">{sugestao.pasta}</span>}
              </li>
            );
          })}
        </ul>
        <div className="busca-nota-dicas" aria-hidden="true">
          <span>
            <kbd>↑</kbd> <kbd>↓</kbd> navegar
          </span>
          <span>
            <kbd>Enter</kbd> abrir
          </span>
          <span>
            <kbd>Ctrl+Enter</kbd> nova aba
          </span>
          <span>
            <kbd>Esc</kbd> fechar
          </span>
        </div>
      </div>
    </Modal>
  );
}
