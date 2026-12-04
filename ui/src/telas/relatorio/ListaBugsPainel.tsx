import { useEffect, useMemo } from "react";
import { Bug as IconeBug, Image as IconeImagem, Paperclip, Plus, RefreshCw, Search } from "lucide-react";
import "../../estilos/relatorio.css";
import { navegarPorSetas } from "../comum/navegacaoLista";
import {
  carregarBugs,
  definirBuscaBugs,
  escolherBug,
  filtrarBugs,
  formatarDataHora,
  useEstadoRelatorio,
} from "./estadoRelatorio";

/** Lista de bugs reportados no painel esquerdo (zonas 3a, 3b e 3c). */
export function ListaBugsPainel() {
  const { bugs, erroLista, carregando, busca, idEscolhido, idNovo } = useEstadoRelatorio();

  useEffect(() => {
    if (bugs === null && !carregando && erroLista === null) carregarBugs();
  }, [bugs, carregando, erroLista]);

  const filtrados = useMemo(() => filtrarBugs(bugs ?? [], busca), [bugs, busca]);

  return (
    <div className="painel-modulo-lista relatorio-painel">
      <div className="painel-modulo-cabecalho">
        <span className="rotulo-painel">Bugs reportados</span>
        <span className="relatorio-painel-acoes">
          <button
            type="button"
            className="botao-painel"
            aria-label="Atualizar a lista de bugs"
            title="Atualizar a lista de bugs"
            disabled={carregando}
            onClick={() => carregarBugs()}
          >
            <RefreshCw className={carregando ? "icone-sm sessoes-girando" : "icone-sm"} strokeWidth={1.75} aria-hidden />
          </button>
          <button
            type="button"
            className="botao-painel"
            aria-label="Reportar um bug novo"
            title="Reportar um bug novo"
            onClick={() => escolherBug(null)}
          >
            <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
          </button>
        </span>
      </div>

      <div className="painel-modulo-ferramentas" role="search">
        <label className="filtro-menu painel-modulo-busca">
          <Search className="icone-sm" strokeWidth={1.75} aria-hidden />
          <input
            type="search"
            placeholder="Buscar bug..."
            aria-label="Buscar nos bugs reportados"
            value={busca}
            onChange={(e) => definirBuscaBugs(e.target.value)}
          />
        </label>
      </div>

      {erroLista && (
        <p className="painel-erro" role="alert">
          <span>Não foi possível ler os bugs: {erroLista}</span>
        </p>
      )}

      <div className="painel-modulo-itens relatorio-lista" onKeyDown={(e) => navegarPorSetas(e, "button.item-bug")}>
        {bugs === null && erroLista === null && (
          <p className="legenda" role="status">
            Carregando bugs...
          </p>
        )}
        {filtrados.map((b) => {
          const prints = b.arquivos.filter((a) => a.tipo === "print").length;
          const anexos = b.arquivos.length - prints;
          return (
            <button
              key={b.id}
              type="button"
              className={b.id === idNovo ? "item-lista-modulo item-bug item-bug-novo" : "item-lista-modulo item-bug"}
              aria-current={b.id === idEscolhido ? "true" : undefined}
              title={b.titulo}
              onClick={() => escolherBug(b.id)}
            >
              <IconeBug className="icone-sm" strokeWidth={1.75} aria-hidden />
              <span className="texto-item">
                <strong>{b.titulo}</strong>
                <span className="legenda item-bug-meta">
                  <span>{formatarDataHora(b.criado_em)}</span>
                  {prints > 0 && (
                    <span className="item-bug-contagem" title={`${prints} ${prints === 1 ? "print" : "prints"}`}>
                      <IconeImagem className="icone-sm" strokeWidth={1.75} aria-hidden />
                      {prints}
                    </span>
                  )}
                  {anexos > 0 && (
                    <span className="item-bug-contagem" title={`${anexos} ${anexos === 1 ? "anexo" : "anexos"}`}>
                      <Paperclip className="icone-sm" strokeWidth={1.75} aria-hidden />
                      {anexos}
                    </span>
                  )}
                </span>
              </span>
            </button>
          );
        })}
        {bugs && bugs.length === 0 && (
          <p className="legenda relatorio-lista-vazia">Nenhum bug reportado ainda. Os que você enviar aparecem aqui.</p>
        )}
        {bugs && bugs.length > 0 && filtrados.length === 0 && (
          <p className="legenda relatorio-lista-vazia">Nenhum bug corresponde à busca.</p>
        )}
      </div>
    </div>
  );
}
