// Tela do módulo Sticky Notes e Foco na janela principal (zonas 5 e 6): troca entre o Mural,
// a Nota aberta e a Fila de Foco, e desenha o modal Excluir e o toast com Desfazer.
import { useEffect, useId } from "react";
import { Plus, Trash2, X } from "lucide-react";
import { atalhoDoComando } from "../../casca/atalhos";
import { registrarComandos } from "../../casca/comandos";
import { Modal } from "../../componentes/Modal";
import { ScreenHeader } from "../../componentes/ScreenHeader";
import type { DestinoNota } from "../../editor/registroEditores";
import {
  cancelarExclusao,
  excluirNota,
  fecharToast,
  usePedidoExclusao,
  useToastSticky,
} from "./acoesSticky";
import { useNotas } from "./estadoNotas";
import { abrirFilaDeFoco, abrirMural, criarNotaSticky, useSticky } from "./estadoSticky";
import { FilaFoco } from "./FilaFoco";
import { MuralNotas } from "./MuralNotas";
import { NotaAberta } from "./NotaAberta";
import { contar, notasAtivas } from "./notasLogica";

const NOME_MODULO = "Sticky Notes e Foco";

function ModalExcluir() {
  const nota = usePedidoExclusao();
  const idTitulo = useId();
  const idTexto = useId();
  if (nota === null) return null;
  return (
    <Modal
      papel="alertdialog"
      idTitulo={idTitulo}
      idDescricao={idTexto}
      aoFechar={cancelarExclusao}
      classeModal="sn-modal"
      focoInicial="[data-foco-inicial]"
    >
      <div className="sn-cab-modal">
        <Trash2 className="icone-md" strokeWidth={1.75} aria-hidden />
        <h2 id={idTitulo}>Excluir nota?</h2>
      </div>
      <p id={idTexto}>
        A nota “{nota.titulo}” vai para a lixeira do app. Você pode restaurá-la depois pelo histórico.
      </p>
      <p className="sn-dica-esc">
        <kbd>Esc</kbd> cancela. O foco começa em Cancelar.
      </p>
      <div className="sn-modal-acoes">
        <button type="button" className="sn-botao" data-foco-inicial="" onClick={cancelarExclusao}>
          Cancelar
        </button>
        <button
          type="button"
          className="sn-botao sn-botao-perigo"
          onClick={() => {
            cancelarExclusao();
            void excluirNota(nota.id);
          }}
        >
          <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
          Excluir nota
        </button>
      </div>
    </Modal>
  );
}

function ToastDoModulo() {
  const toast = useToastSticky();
  if (toast === null) return null;
  return (
    <div className="sn-toast" role="status" aria-live="polite" key={toast.id}>
      <span>{toast.texto}</span>
      {toast.desfazer !== undefined && (
        <button type="button" className="sn-botao sn-botao-discreto" onClick={toast.desfazer.executar}>
          {toast.desfazer.rotulo}
        </button>
      )}
      <button type="button" className="sn-btn-icone sn-pequeno" aria-label="Fechar aviso" onClick={fecharToast}>
        <X aria-hidden strokeWidth={1.75} />
      </button>
    </div>
  );
}

export function TelaSticky({
  ativo,
  aoAbrirNota,
}: {
  ativo: boolean;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
}) {
  const ui = useSticky();
  const { notas, carregada, pasta } = useNotas();
  const nomePasta = pasta ?? "Sticky Notes";
  const ativas = notasAtivas(notas);
  const nota = ui.visao === "nota" ? notas.find((n) => n.id === ui.notaId) : undefined;

  // Comandos da paleta; com o módulo na frente, Ctrl+N cria uma nota adesiva em vez de uma nota do cofre.
  useEffect(() => {
    return registrarComandos([
      {
        id: "sticky-nova-nota",
        rotulo: "Nova nota adesiva",
        grupo: "Sticky Notes e Foco",
        executar: () => void criarNotaSticky(),
      },
      { id: "sticky-fila-foco", rotulo: "Abrir a Fila de Foco", grupo: "Sticky Notes e Foco", executar: abrirFilaDeFoco },
    ]);
  }, []);
  useEffect(() => {
    if (!ativo) return;
    return registrarComandos([
      {
        id: "nova-nota",
        rotulo: "Nova nota adesiva",
        grupo: "Arquivo",
        atalho: atalhoDoComando("nova-nota"),
        executar: () => void criarNotaSticky(),
      },
    ]);
  }, [ativo]);

  // A nota aberta sumiu (excluída em outro lugar): volta ao mural.
  useEffect(() => {
    if (ui.visao === "nota" && carregada && nota === undefined) abrirMural();
  }, [ui.visao, carregada, nota]);

  let conteudo;
  if (ui.visao === "foco") {
    conteudo = <FilaFoco aoAbrirNota={aoAbrirNota} />;
  } else if (ui.visao === "nota" && nota !== undefined) {
    conteudo = (
      <NotaAberta
        key={nota.id}
        nota={nota}
        pastaRaiz={NOME_MODULO}
        pedidoFocoTitulo={ui.pedidoFocoTitulo}
        aoAbrirNota={aoAbrirNota}
      />
    );
  } else {
    const vazio = carregada && notas.length === 0;
    conteudo = (
      <div className="tela-estrutura-fixa">
        <ScreenHeader
          titulo="Todas as notas"
          meta={`${contar(ativas.length, "nota", "notas")} · pasta ${nomePasta}/`}
          acoes={
            <button
              type="button"
              className={vazio ? "sn-botao" : "sn-botao sn-botao-primario"}
              title="Nova nota (Ctrl+N)"
              onClick={() => void criarNotaSticky()}
            >
              <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
              <span>Nova nota</span>
            </button>
          }
        />
        <div className="tela-estrutura-corpo-grade sn-corpo sn-corpo-grade">
          <MuralNotas ui={ui} pasta={nomePasta} />
        </div>
      </div>
    );
  }

  return (
    <div className="sn-raiz sn-tela">
      {conteudo}
      <ToastDoModulo />
      <ModalExcluir />
    </div>
  );
}
