import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  FileText,
  LayoutTemplate,
  Plus,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import "../../estilos/templates.css";
import { Modal } from "../../componentes/Modal";
import { navegarPorSetas } from "../comum/navegacaoLista";
import type { ResumoDeMolde } from "./apiMoldes";
import {
  carregarListaMoldes,
  definirBuscaMoldes,
  escolherMoldePainel,
  useEstadoTemplates,
} from "./estadoTemplates";
import { tituloMolde } from "./formularioMolde";

const EXEMPLO_NOVO_MOLDE = `---
id: meu_molde
description: Descrição curta do molde
target_path: Notas/{{ data }}-{{ titulo | slug }}.md
collision: rename
fields:
  - name: titulo
    type: string
    required: true
  - name: data
    type: date
    required: true
---

# {{ titulo }}

Conteúdo inicial da nota.
`;

/** Modal acessível de orientação para criar um novo molde em Templates/AI/. */
function ModalNovoMolde({ aoFechar }: { aoFechar: () => void }) {
  const [copiado, setCopiado] = useState(false);

  function copiarExemplo() {
    if (!navigator.clipboard) return;
    navigator.clipboard
      .writeText(EXEMPLO_NOVO_MOLDE)
      .then(() => {
        setCopiado(true);
        window.setTimeout(() => setCopiado(false), 2000);
      })
      .catch(() => {
        setCopiado(false);
      });
  }

  return (
    <Modal
      papel="dialog"
      idTitulo="templates-novo-molde-titulo"
      aoFechar={aoFechar}
      fecharNoFundo
      classeModal="templates-modal-dialogo"
    >
      <div className="templates-modal-cabecalho">
        <div className="templates-modal-titulo-wrap">
          <LayoutTemplate className="icone-sm" strokeWidth={1.75} aria-hidden />
          <h2 id="templates-novo-molde-titulo">Criar novo molde</h2>
        </div>
        <button
          type="button"
          className="botao-icone-modulo"
          aria-label="Fechar"
          data-foco-inicial=""
          onClick={aoFechar}
        >
          <X className="icone-sm" strokeWidth={1.75} aria-hidden />
        </button>
      </div>

      <p className="templates-modal-texto">
        Crie uma nota Markdown na pasta <code className="mono">Templates/AI/</code> do seu cofre
        seguindo a estrutura abaixo e clique em atualizar na lista de moldes.
      </p>

      <pre className="templates-modal-codigo mono">{EXEMPLO_NOVO_MOLDE}</pre>

      <div className="templates-modal-rodape">
        <button type="button" className="botao" onClick={copiarExemplo}>
          {copiado ? (
            <>
              <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
              Exemplo copiado
            </>
          ) : (
            <>
              <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
              Copiar exemplo
            </>
          )}
        </button>
        <button type="button" className="botao botao-primario" onClick={aoFechar}>
          Entendi
        </button>
      </div>
    </Modal>
  );
}

/** Item individual da lista de moldes. */
function ItemMoldeLista({
  molde,
  selecionado,
  qtdCampos,
  aoEscolher,
}: {
  molde: ResumoDeMolde;
  selecionado: boolean;
  qtdCampos?: number;
  aoEscolher: (id: string) => void;
}) {
  const titulo = tituloMolde(molde.id) || molde.id;
  return (
    <button
      type="button"
      className="item-lista-modulo item-molde"
      aria-current={selecionado ? "true" : undefined}
      title={molde.description ? `${titulo} (${molde.id}) — ${molde.description}` : `${titulo} (${molde.id})`}
      onClick={() => aoEscolher(molde.id)}
    >
      <FileText className="icone-sm templates-item-icone" strokeWidth={1.75} aria-hidden />
      <span className="texto-item">
        <span className="templates-item-linha-topo">
          <strong>{titulo}</strong>
          {typeof qtdCampos === "number" && (
            <span
              className="templates-item-badge-campos"
              aria-label={`${qtdCampos} ${qtdCampos === 1 ? "campo" : "campos"}`}
              title={`${qtdCampos} ${qtdCampos === 1 ? "campo" : "campos"}`}
            >
              {qtdCampos}
            </span>
          )}
        </span>
        {molde.description && <span className="legenda">{molde.description}</span>}
      </span>
    </button>
  );
}

/** Lista de moldes no painel esquerdo (zona 3a/3b/3c), seguindo o componente SidePanelList. */
export function ListaTemplatesPainel() {
  const { lista, erroLista, atualizando, busca, idEscolhido, recentes, contagemCampos } =
    useEstadoTemplates();
  const [mostrarProblemas, setMostrarProblemas] = useState(false);
  const [mostrarModalNovo, setMostrarModalNovo] = useState(false);

  useEffect(() => {
    if (lista === null && !atualizando && erroLista === null) {
      carregarListaMoldes();
    }
  }, [lista, atualizando, erroLista]);

  const moldes = useMemo(() => lista?.templates ?? [], [lista]);
  const termo = busca.trim().toLowerCase();

  const filtrados = useMemo(() => {
    if (!termo) return moldes;
    return moldes.filter((m) => {
      const titulo = tituloMolde(m.id).toLowerCase();
      return (
        m.id.toLowerCase().includes(termo) ||
        titulo.includes(termo) ||
        m.description.toLowerCase().includes(termo)
      );
    });
  }, [moldes, termo]);

  const moldesRecentes = useMemo(() => {
    if (termo || recentes.length === 0) return [];
    const mapa = new Map(moldes.map((m) => [m.id, m]));
    return recentes
      .map((id) => mapa.get(id))
      .filter((m): m is ResumoDeMolde => m !== undefined);
  }, [moldes, recentes, termo]);

  const idsRecentes = useMemo(() => new Set(moldesRecentes.map((m) => m.id)), [moldesRecentes]);
  const moldesRestantes = useMemo(
    () => (termo ? filtrados : filtrados.filter((m) => !idsRecentes.has(m.id))),
    [filtrados, idsRecentes, termo],
  );

  const problemas = lista?.problems ?? [];
  const totalMoldes = moldes.length;

  return (
    <div className="painel-modulo-lista templates-painel-lista">
      <div className="painel-modulo-cabecalho">
        <span className="templates-painel-titulo-wrap">
          <span className="rotulo-painel">Templates</span>
          {lista !== null && (
            <span className="templates-painel-contador" aria-label={`${totalMoldes} moldes`}>
              {totalMoldes}
            </span>
          )}
        </span>
        <button
          type="button"
          className="botao-painel"
          aria-label="Atualizar moldes"
          title="Atualizar moldes"
          disabled={atualizando}
          onClick={() => carregarListaMoldes()}
        >
          <RefreshCw
            className={atualizando ? "icone-sm sessoes-girando" : "icone-sm"}
            strokeWidth={1.75}
            aria-hidden
          />
        </button>
      </div>

      <div className="painel-modulo-ferramentas templates-painel-ferramentas" role="search">
        <label className="filtro-menu painel-modulo-busca">
          <Search className="icone-sm" strokeWidth={1.75} aria-hidden />
          <input
            type="search"
            placeholder="Buscar molde..."
            aria-label="Buscar moldes"
            value={busca}
            onChange={(e) => definirBuscaMoldes(e.target.value)}
          />
        </label>

        <button
          type="button"
          className="botao templates-botao-novo-molde"
          onClick={() => setMostrarModalNovo(true)}
        >
          <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
          Novo molde
        </button>

        {problemas.length > 0 && (
          <div className="templates-painel-aviso">
            <button
              type="button"
              className="templates-aviso-gatilho"
              aria-expanded={mostrarProblemas}
              onClick={() => setMostrarProblemas((m) => !m)}
            >
              <AlertTriangle className="icone-sm" strokeWidth={1.75} aria-hidden />
              <span>
                {problemas.length}{" "}
                {problemas.length === 1 ? "molde com problema" : "moldes com problema"}
              </span>
            </button>
            {mostrarProblemas && (
              <ul className="legenda painel-modulo-problemas">
                {problemas.map((p, i) => (
                  <li key={`${p.note}-${i}`}>
                    <span className="mono">{p.note}</span>: {p.message}
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </div>

      {erroLista && (
        <div className="templates-painel-erro" role="alert">
          <p>{erroLista}</p>
          <button
            type="button"
            className="botao templates-painel-tentar"
            onClick={() => carregarListaMoldes()}
          >
            Tentar novamente
          </button>
        </div>
      )}

      <div
        className="painel-modulo-itens templates-painel-itens"
        onKeyDown={(e) => navegarPorSetas(e, "button.item-molde")}
      >
        {lista === null && erroLista === null && (
          <p className="legenda templates-painel-estado" role="status">
            Carregando moldes...
          </p>
        )}

        {moldesRecentes.length > 0 && (
          <div className="templates-grupo-lista" role="group" aria-label="Moldes recentes">
            <span className="templates-grupo-rotulo">RECENTES</span>
            {moldesRecentes.map((m) => (
              <ItemMoldeLista
                key={`recente-${m.id}`}
                molde={m}
                selecionado={m.id === idEscolhido}
                qtdCampos={contagemCampos[m.id]}
                aoEscolher={(id) => void escolherMoldePainel(id)}
              />
            ))}
          </div>
        )}

        {moldesRestantes.length > 0 && (
          <div
            className="templates-grupo-lista"
            role="group"
            aria-label={
              termo
                ? "Resultados da busca"
                : moldesRecentes.length > 0
                  ? "Outros moldes"
                  : "Todos os moldes"
            }
          >
            <span className="templates-grupo-rotulo">
              {termo
                ? `RESULTADOS (${moldesRestantes.length})`
                : moldesRecentes.length > 0
                  ? `OUTROS MOLDES (${moldesRestantes.length})`
                  : `TODOS OS MOLDES (${totalMoldes})`}
            </span>
            {moldesRestantes.map((m) => (
              <ItemMoldeLista
                key={m.id}
                molde={m}
                selecionado={m.id === idEscolhido}
                qtdCampos={contagemCampos[m.id]}
                aoEscolher={(id) => void escolherMoldePainel(id)}
              />
            ))}
          </div>
        )}

        {lista && totalMoldes === 0 && (
          <div className="templates-painel-vazio">
            <LayoutTemplate className="icone-md" strokeWidth={1.75} aria-hidden />
            <p className="legenda">Nenhum molde encontrado no cofre.</p>
          </div>
        )}

        {lista && totalMoldes > 0 && filtrados.length === 0 && (
          <div className="templates-painel-vazio">
            <p className="legenda">Nenhum molde corresponde à busca.</p>
            <button
              type="button"
              className="botao templates-painel-tentar"
              onClick={() => definirBuscaMoldes("")}
            >
              Limpar busca
            </button>
          </div>
        )}
      </div>

      {mostrarModalNovo && <ModalNovoMolde aoFechar={() => setMostrarModalNovo(false)} />}
    </div>
  );
}
