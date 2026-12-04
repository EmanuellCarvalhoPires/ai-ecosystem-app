import { ArrowLeft, ArrowRight, Copy, FolderSearch, History, MoreVertical, Pencil } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { mensagemDeErro } from "../api";
import { caminhoRenomeado, erroDeNome } from "../arquivos/arvore";
import { salvarAntesDeFechar } from "../editor/registroEditores";
import { arquivoRenomear } from "../navegacao/apiNavegacao";
import { MenuContexto, type ItemMenu } from "./MenuContexto";

/** Largura mínima do menu (a do `.menu-contexto`) e folga abaixo do botão. */
const LARGURA_MENU_PX = 200;
const MARGEM_MENU_PX = 4;

/** Partes do caminho para a trilha: pastas e, por último, o nome sem ".md". */
export function partesDoCaminho(caminho: string): string[] {
  const partes = caminho.split("/").filter((p) => p !== "");
  if (partes.length === 0) return [];
  const ultimo = partes[partes.length - 1];
  partes[partes.length - 1] = ultimo.toLowerCase().endsWith(".md") ? ultimo.slice(0, -3) : ultimo;
  return partes;
}

export interface PropsBarraNavegacao {
  /** Caminho do arquivo da aba ativa, ou null (módulos). */
  caminho: string | null;
  /** Título mostrado quando a aba não é um arquivo (módulos). */
  titulo: string;
  podeVoltar: boolean;
  podeAvancar: boolean;
  aoVoltar: () => void;
  aoAvancar: () => void;
  aoCopiarCaminho: (caminho: string) => void;
  aoCopiarCaminhoAbsoluto: (caminho: string) => void;
  aoRevelar: (caminho: string) => void;
  /** Só para notas Markdown. */
  aoVerHistorico: (() => void) | null;
  /** Atualiza abas e estado da casca após renomear o arquivo pela trilha. */
  aoRenomeado?: (de: string, para: string, ehPasta: boolean) => void;
  /** Reporta erros ao painel quando a renomeação ou o salvamento prévio falhar. */
  aoErro?: (mensagem: string | null) => void;
}

/**
 * Barra de navegação sob as abas: voltar e avançar pelas abas visitadas, a
 * trilha do caminho do arquivo ativo e o menu de ações do arquivo.
 */
export function BarraNavegacao({
  caminho,
  titulo,
  podeVoltar,
  podeAvancar,
  aoVoltar,
  aoAvancar,
  aoCopiarCaminho,
  aoCopiarCaminhoAbsoluto,
  aoRevelar,
  aoVerHistorico,
  aoRenomeado,
  aoErro,
}: PropsBarraNavegacao) {
  // Posição do menu aberto (sob o botão "Mais opções"); null com o menu fechado.
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [editando, setEditando] = useState<string | null>(null);
  const [erroNome, setErroNome] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);
  const botaoMais = useRef<HTMLButtonElement | null>(null);
  // O mousedown fora do menu o fecha antes do clique; sem esta marca, clicar no
  // botão com o menu aberto o fecharia e reabriria na hora.
  const estavaAberto = useRef(false);
  // Evita confirmar duas vezes (Enter seguido do blur) ou após cancelamento.
  const confirmandoRef = useRef(false);
  const idErro = useId();
  const fecharMenu = useCallback(() => setMenu(null), []);

  // Cancela edição em curso se a aba/arquivo mudar.
  useEffect(() => {
    setEditando(null);
    setErroNome(null);
    setSalvando(false);
    confirmandoRef.current = false;
  }, [caminho]);

  function iniciarEdicao() {
    if (caminho === null || aoRenomeado === undefined || salvando) return;
    const partesCaminho = partesDoCaminho(caminho);
    const atual = partesCaminho[partesCaminho.length - 1] ?? "";
    confirmandoRef.current = false;
    setErroNome(null);
    setEditando(atual);
  }

  function cancelarEdicao() {
    confirmandoRef.current = true;
    setEditando(null);
    setErroNome(null);
  }

  async function confirmarEdicao() {
    if (editando === null || caminho === null || aoRenomeado === undefined || confirmandoRef.current || salvando) {
      return;
    }
    const partesCaminho = partesDoCaminho(caminho);
    const atual = partesCaminho[partesCaminho.length - 1] ?? "";
    if (editando === atual) {
      cancelarEdicao();
      return;
    }
    const erro = erroDeNome(editando);
    if (erro !== null) {
      setErroNome(erro);
      return;
    }
    const para = caminhoRenomeado(caminho, editando, false);
    if (para === caminho) {
      cancelarEdicao();
      return;
    }
    confirmandoRef.current = true;
    setSalvando(true);
    setErroNome(null);
    try {
      let salvo: boolean;
      try {
        salvo = await salvarAntesDeFechar(caminho);
      } catch {
        salvo = false;
      }
      if (!salvo) {
        const msg = "Salve a nota antes de renomear.";
        aoErro?.(msg);
        setErroNome(msg);
        confirmandoRef.current = false;
        setSalvando(false);
        return;
      }
      const relatorio = await arquivoRenomear(caminho, para);
      setEditando(null);
      aoRenomeado(caminho, para, false);
      const problemas = [...relatorio.notas_com_conflito, ...relatorio.notas_com_erro];
      if (problemas.length > 0) {
        aoErro?.(
          `Links atualizados em ${relatorio.notas_atualizadas.length} notas; ${problemas.length} notas não foram atualizadas porque mudaram ou não puderam ser lidas: ${problemas.join(", ")}.`,
        );
      } else {
        aoErro?.(null);
      }
    } catch (e: unknown) {
      const msg = mensagemDeErro(e);
      aoErro?.(msg);
      setErroNome(msg);
      confirmandoRef.current = false;
    } finally {
      setSalvando(false);
    }
  }

  function alternarMenu() {
    if (estavaAberto.current) {
      estavaAberto.current = false;
      return;
    }
    const caixa = botaoMais.current?.getBoundingClientRect();
    if (caixa === undefined) return;
    // O menu mede ~200 px: alinha a borda direita dele à do botão.
    setMenu({ x: caixa.right - LARGURA_MENU_PX, y: caixa.bottom + MARGEM_MENU_PX });
  }

  /** Itens do menu de ações do arquivo ativo. */
  function itensDoMenu(arquivo: string): ItemMenu[] {
    const itens: ItemMenu[] = [];
    if (aoRenomeado !== undefined) {
      itens.push({ id: "renomear", rotulo: "Renomear", icone: Pencil, acao: iniciarEdicao });
    }
    itens.push(
      { id: "copiar-caminho", rotulo: "Copiar caminho relativo", icone: Copy, acao: () => aoCopiarCaminho(arquivo) },
      {
        id: "copiar-caminho-absoluto",
        rotulo: "Copiar caminho absoluto",
        icone: Copy,
        acao: () => aoCopiarCaminhoAbsoluto(arquivo),
      },
      { id: "revelar", rotulo: "Mostrar na árvore", icone: FolderSearch, acao: () => aoRevelar(arquivo) },
    );
    if (aoVerHistorico !== null) {
      itens.push({ id: "historico", rotulo: "Histórico de versão", icone: History, acao: aoVerHistorico });
    }
    return itens;
  }

  const partes = caminho === null ? [titulo] : partesDoCaminho(caminho);

  return (
    <div className="barra-navegacao">
      <div className="barra-navegacao-setas">
        <button
          type="button"
          className="botao-painel"
          aria-label="Voltar"
          title="Voltar"
          disabled={!podeVoltar}
          onClick={aoVoltar}
        >
          <ArrowLeft size={16} aria-hidden="true" />
        </button>
        <button
          type="button"
          className="botao-painel"
          aria-label="Avançar"
          title="Avançar"
          disabled={!podeAvancar}
          onClick={aoAvancar}
        >
          <ArrowRight size={16} aria-hidden="true" />
        </button>
      </div>
      <nav
        className={editando !== null ? "barra-navegacao-trilha trilha-editando" : "barra-navegacao-trilha"}
        aria-label="Caminho do arquivo"
      >
        {partes.map((parte, i) => {
          const ehUltimo = i === partes.length - 1;
          const podeEditar = ehUltimo && caminho !== null && aoRenomeado !== undefined;
          return (
            <span key={`${i}-${parte}`} className="trilha-parte">
              {i > 0 && <span className="trilha-separador">/</span>}
              {!ehUltimo && caminho !== null ? (
                <button
                  type="button"
                  className="botao-link trilha-pasta"
                  title="Mostrar na árvore"
                  onClick={() => aoRevelar(caminho)}
                >
                  {parte}
                </button>
              ) : podeEditar && editando !== null ? (
                <span className="trilha-atual-edicao">
                  <input
                    type="text"
                    className="campo trilha-campo-renomear"
                    aria-label="Novo nome do arquivo"
                    aria-invalid={erroNome !== null ? true : undefined}
                    aria-describedby={erroNome !== null ? idErro : undefined}
                    autoFocus
                    disabled={salvando}
                    value={editando}
                    onFocus={(e) => e.currentTarget.select()}
                    onChange={(e) => {
                      setErroNome(null);
                      setEditando(e.target.value);
                    }}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === "Enter") {
                        e.preventDefault();
                        void confirmarEdicao();
                      } else if (e.key === "Escape") {
                        e.preventDefault();
                        cancelarEdicao();
                      }
                    }}
                    onBlur={() => {
                      void confirmarEdicao();
                    }}
                  />
                  {erroNome !== null && (
                    <div id={idErro} className="trilha-erro-nome" role="alert">
                      {erroNome}
                    </div>
                  )}
                </span>
              ) : podeEditar ? (
                <span className="trilha-atual-grupo">
                  <span
                    className="trilha-atual trilha-atual-editavel"
                    title={`${parte} (clique duas vezes para renomear)`}
                    onDoubleClick={iniciarEdicao}
                  >
                    {parte}
                  </span>
                  <button
                    type="button"
                    className="trilha-botao-renomear"
                    aria-label="Renomear arquivo"
                    title="Renomear arquivo"
                    onClick={iniciarEdicao}
                  >
                    <Pencil strokeWidth={1.75} aria-hidden="true" />
                  </button>
                </span>
              ) : (
                <span className={ehUltimo ? "trilha-atual" : undefined}>{parte}</span>
              )}
            </span>
          );
        })}
      </nav>
      <div className="barra-navegacao-menu">
        {caminho !== null && (
          <button
            ref={botaoMais}
            type="button"
            className="botao-painel"
            aria-label="Mais opções"
            title="Mais opções"
            aria-haspopup="menu"
            aria-expanded={menu !== null}
            onMouseDown={() => {
              estavaAberto.current = menu !== null;
            }}
            onClick={alternarMenu}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown" && menu === null) {
                e.preventDefault();
                alternarMenu();
              }
            }}
          >
            <MoreVertical size={16} aria-hidden="true" />
          </button>
        )}
        {menu !== null && caminho !== null && (
          <MenuContexto x={menu.x} y={menu.y} itens={itensDoMenu(caminho)} aoFechar={fecharMenu} />
        )}
      </div>
    </div>
  );
}
