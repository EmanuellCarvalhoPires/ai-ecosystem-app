// Paleta de comandos (Ctrl+P): busca aproximada pelo rótulo dos comandos
// registrados e executa o escolhido. Consulta vazia mostra os usados por último.
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Search } from "lucide-react";
import { Modal } from "../componentes/Modal";
import {
  CHAVE_RECENTES_COMANDOS,
  filtrarComandos,
  lerRecentes,
  listarComandos,
  registrarUso,
  type Comando,
} from "./comandos";

/** Lê os comandos recentes do armazenamento local; sem armazenamento, vazio. */
function recentesSalvos(): string[] {
  try {
    return lerRecentes(localStorage.getItem(CHAVE_RECENTES_COMANDOS));
  } catch {
    return [];
  }
}

/** Modal da paleta de comandos. */
export function PaletaComandos({ aoFechar }: { aoFechar: () => void }) {
  const [consulta, setConsulta] = useState("");
  const [selecionado, setSelecionado] = useState(0);
  const [recentes] = useState<string[]>(recentesSalvos);
  // Os comandos valem enquanto a paleta está aberta.
  const [todos] = useState<Comando[]>(listarComandos);
  const listaRef = useRef<HTMLUListElement>(null);
  const idLista = useId();

  const itens = useMemo(() => filtrarComandos(todos, consulta, recentes), [todos, consulta, recentes]);

  // Mantém o item selecionado à vista.
  useEffect(() => {
    const item = listaRef.current?.querySelector<HTMLElement>(`#${CSS.escape(idOpcao(selecionado))}`);
    item?.scrollIntoView({ block: "nearest" });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selecionado, itens]);

  /** Registra o uso, fecha a paleta e executa o comando. */
  function executar(comando: Comando | undefined) {
    if (!comando) return;
    try {
      localStorage.setItem(CHAVE_RECENTES_COMANDOS, JSON.stringify(registrarUso(recentes, comando.id)));
    } catch {
      // Sem armazenamento: os recentes não são guardados.
    }
    aoFechar();
    comando.executar();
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
      executar(itens[selecionado]);
    }
  }

  const idOpcao = (indice: number) => `${idLista}-${indice}`;
  const semConsulta = consulta.trim() === "";
  const conjuntoRecentes = useMemo(() => new Set(recentes), [recentes]);

  function grupoDeExibicao(comando: Comando): string | null {
    if (!semConsulta) return null;
    if (conjuntoRecentes.has(comando.id)) return "Usados por último";
    return comando.grupo ?? "Outros";
  }

  return (
    <Modal rotulo="Paleta de comandos" aoFechar={aoFechar} topo fecharNoFundo permitirPaletas classeModal="modal-busca-nota">
      <div onKeyDown={aoTeclar} className="busca-nota-conteudo">
        <div className="busca-nota-campo">
          <Search aria-hidden />
          <input
            type="text"
            className="campo"
            autoFocus
            aria-label="Digite um comando"
            placeholder="Digite um comando"
            aria-controls={idLista}
            aria-activedescendant={itens.length > 0 ? idOpcao(selecionado) : undefined}
            value={consulta}
            onChange={(e) => {
              setConsulta(e.target.value);
              setSelecionado(0);
            }}
          />
        </div>
        {itens.length === 0 && <p className="legenda busca-nota-aviso">Nenhum comando encontrado.</p>}
        <ul id={idLista} className="lista-busca-nota" role="listbox" aria-label="Comandos" ref={listaRef}>
          {itens.map((comando, indice) => {
            const grupoAtual = grupoDeExibicao(comando);
            const grupoAnterior = indice > 0 ? grupoDeExibicao(itens[indice - 1]) : null;
            const mostrarCabecalho = grupoAtual !== null && grupoAtual !== grupoAnterior;
            return (
              <li
                key={comando.id}
                role="presentation"
                className="item-busca-envoltorio"
              >
                {mostrarCabecalho && (
                  <div className="rotulo-painel busca-nota-grupo" aria-hidden="true">
                    {grupoAtual}
                  </div>
                )}
                <div
                  id={idOpcao(indice)}
                  role="option"
                  aria-selected={indice === selecionado}
                  className="item-busca-nota"
                  onMouseDown={(e) => e.preventDefault()}
                  onMouseMove={() => setSelecionado(indice)}
                  onClick={() => executar(comando)}
                >
                  {comando.grupo !== undefined && (
                    <span className="item-busca-esmaecido item-busca-grupo">{comando.grupo}:</span>
                  )}
                  <strong className="item-busca-nome">{comando.rotulo}</strong>
                  {comando.atalho !== undefined && (
                    <kbd className="item-busca-esmaecido item-busca-pasta">{comando.atalho}</kbd>
                  )}
                </div>
              </li>
            );
          })}
        </ul>
        <div className="busca-nota-dicas" aria-hidden="true">
          <span>
            <kbd>↑</kbd> <kbd>↓</kbd> navegar
          </span>
          <span>
            <kbd>Enter</kbd> executar
          </span>
          <span>
            <kbd>Esc</kbd> fechar
          </span>
        </div>
      </div>
    </Modal>
  );
}
