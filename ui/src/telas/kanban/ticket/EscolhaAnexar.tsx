import { useRef, type KeyboardEvent } from "react";
import { FileText, Paperclip, ScrollText, SquareKanban } from "lucide-react";
import { Popover } from "./Popover";

export interface PropsEscolhaAnexar {
  aoEscolherArquivo: () => void;
  aoEscolherNota: () => void;
  aoEscolherKanban: () => void;
  aoEscolherLog: () => void;
  aoFechar: () => void;
}

/** Pequeno menu de escolha exibido ao clicar em "Anexar": Arquivo, Nota do cofre, Kanban ou Log. */
export function EscolhaAnexar({
  aoEscolherArquivo,
  aoEscolherNota,
  aoEscolherKanban,
  aoEscolherLog,
  aoFechar,
}: PropsEscolhaAnexar) {
  const botoesRef = useRef<Array<HTMLButtonElement | null>>([]);

  const opcoes = [
    {
      id: "arquivo",
      rotulo: "Arquivo",
      dica: "Escolher no seu computador",
      Icone: Paperclip,
      executar: () => {
        aoFechar();
        aoEscolherArquivo();
      },
    },
    {
      id: "nota",
      rotulo: "Nota do cofre",
      dica: "Linkar uma nota existente",
      Icone: FileText,
      executar: aoEscolherNota,
    },
    {
      id: "kanban",
      rotulo: "Kanban",
      dica: "Linkar outro quadro Kanban",
      Icone: SquareKanban,
      executar: aoEscolherKanban,
    },
    {
      id: "log",
      rotulo: "Log",
      dica: "Linkar um log do AI Log Manager",
      Icone: ScrollText,
      executar: aoEscolherLog,
    },
  ] as const;

  function aoTeclarMenu(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const lista = botoesRef.current;
    const atual = lista.indexOf(document.activeElement as HTMLButtonElement);
    const dir = e.key === "ArrowDown" ? 1 : -1;
    const proximo = (atual + dir + lista.length) % lista.length;
    lista[proximo]?.focus();
  }

  return (
    <Popover titulo="O que você quer anexar?" largura={320} aoFechar={aoFechar}>
      <div className="ai-kanban-attach-choices" role="menu" onKeyDown={aoTeclarMenu}>
        {opcoes.map((opcao, idx) => {
          const { Icone } = opcao;
          return (
            <button
              key={opcao.id}
              ref={(el) => {
                botoesRef.current[idx] = el;
              }}
              type="button"
              className="ai-kanban-attach-choice"
              role="menuitem"
              onClick={opcao.executar}
            >
              <span className="ai-kanban-attach-choice-icon" aria-hidden>
                <Icone size={18} strokeWidth={1.75} />
              </span>
              <span className="ai-kanban-attach-choice-text">
                <span className="ai-kanban-attach-choice-label">{opcao.rotulo}</span>
                <span className="ai-kanban-attach-choice-hint">{opcao.dica}</span>
              </span>
            </button>
          );
        })}
      </div>
    </Popover>
  );
}
