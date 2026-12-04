import { useEffect, useMemo, useState } from "react";
import { FileText, RefreshCw, Search } from "lucide-react";
import "../../estilos/templates.css";
import { navegarPorSetas } from "../comum/navegacaoLista";
import {
  carregarListaMoldes,
  definirBuscaMoldes,
  escolherMoldePainel,
  useEstadoTemplates,
} from "./estadoTemplates";

/** Lista de moldes no painel esquerdo (zona 3a/3b/3c), seguindo o componente SidePanelList. */
export function ListaTemplatesPainel() {
  const { lista, erroLista, atualizando, busca, idEscolhido } = useEstadoTemplates();
  const [mostrarProblemas, setMostrarProblemas] = useState(false);

  useEffect(() => {
    if (lista === null && !atualizando && erroLista === null) {
      carregarListaMoldes();
    }
  }, [lista, atualizando, erroLista]);

  const filtrados = useMemo(() => {
    const moldes = lista?.templates ?? [];
    const termo = busca.trim().toLowerCase();
    if (!termo) return moldes;
    return moldes.filter(
      (m) =>
        m.id.toLowerCase().includes(termo) ||
        m.description.toLowerCase().includes(termo),
    );
  }, [lista, busca]);

  const problemas = lista?.problems ?? [];

  return (
    <div className="painel-modulo-lista">
      <div className="painel-modulo-cabecalho">
        <span className="rotulo-painel">Templates</span>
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

      <div className="painel-modulo-ferramentas" role="search">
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
      </div>

      {erroLista && (
        <p className="painel-erro" role="alert">
          <span>{erroLista}</span>
        </p>
      )}

      {problemas.length > 0 && (
        <div className="painel-modulo-aviso">
          <button
            type="button"
            className="aviso-modulo"
            aria-expanded={mostrarProblemas}
            onClick={() => setMostrarProblemas((m) => !m)}
          >
            {problemas.length}{" "}
            {problemas.length === 1 ? "molde com problema" : "moldes com problema"}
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

      <div
        className="painel-modulo-itens"
        onKeyDown={(e) => navegarPorSetas(e, "button.item-molde")}
      >
        {lista === null && erroLista === null && (
          <p className="legenda" role="status">
            Carregando moldes...
          </p>
        )}
        {filtrados.map((m) => (
          <button
            key={m.id}
            type="button"
            className="item-lista-modulo item-molde"
            aria-current={m.id === idEscolhido ? "true" : undefined}
            title={m.description ? `${m.id} — ${m.description}` : m.id}
            onClick={() => void escolherMoldePainel(m.id)}
          >
            <FileText className="icone-sm" strokeWidth={1.75} aria-hidden />
            <span className="texto-item">
              <strong>{m.id}</strong>
              {m.description && <span className="legenda">{m.description}</span>}
            </span>
          </button>
        ))}
        {lista && lista.templates.length === 0 && (
          <p className="legenda">Nenhum molde encontrado no cofre.</p>
        )}
        {lista && lista.templates.length > 0 && filtrados.length === 0 && (
          <p className="legenda">Nenhum molde corresponde à busca.</p>
        )}
      </div>
    </div>
  );
}
