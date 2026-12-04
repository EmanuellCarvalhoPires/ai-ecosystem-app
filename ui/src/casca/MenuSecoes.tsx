import { useId, useRef, useState, type KeyboardEvent } from "react";
import { ArrowUpRight, ChevronRight, Search } from "lucide-react";
import { useAlteracoesPendentes } from "../componentes/alteracoesPendentes";
import { SECOES_SEGREDOS } from "./modulos";
import { filtrarMenu, proximoIndiceMenu } from "./secoesConfiguracao";
import { pacoteVisivel, usePacotesInstalados } from "./pacotesInstalados";

/** Move o foco entre os botões `[data-item-menu]` do menu com ↑ ↓ Home End. */
function moverFocoNoMenu(menu: HTMLElement | null, e: KeyboardEvent<HTMLElement>): void {
  if (menu === null) return;
  const botoes = Array.from(menu.querySelectorAll<HTMLButtonElement>("button[data-item-menu]"));
  const atual = botoes.indexOf(document.activeElement as HTMLButtonElement);
  // Só age com o foco num item: Home e End dentro do campo de filtro continuam sendo do campo.
  if (atual < 0) return;
  const proximo = proximoIndiceMenu(botoes.length, atual, e.key);
  if (proximo === null) return;
  e.preventDefault();
  botoes[proximo]?.focus();
}

/** Menu das seções de Configurações: agrupado, com ícone, filtro e navegação por setas. */
export function MenuSecoesConfiguracao({
  secaoAtual,
  aparenciaAtiva,
  aoEscolher,
  aoAbrirAparencia,
}: {
  secaoAtual: string;
  /** A aba ativa é a Aparência (o item dela fica marcado em vez da seção). */
  aparenciaAtiva: boolean;
  aoEscolher: (id: string) => void;
  aoAbrirAparencia: () => void;
}) {
  const prefixo = useId().replace(/[^A-Za-z0-9_-]/g, "");
  const menu = useRef<HTMLElement>(null);
  const [filtro, setFiltro] = useState("");
  const [focoId, setFocoId] = useState<string | null>(null);
  const comAlteracoes = useAlteracoesPendentes("configuracoes");
  const instalados = usePacotesInstalados();
  const grupos = filtrarMenu(filtro)
    .map((grupo) => ({
      ...grupo,
      itens: grupo.itens.filter((item) => pacoteVisivel(item.id, instalados)),
    }))
    .filter((grupo) => grupo.itens.length > 0);
  const idsVisiveis = grupos.flatMap((g) => g.itens.map((i) => i.id));
  const idAtivo = aparenciaAtiva ? "aparencia" : secaoAtual;
  // Um só item no ciclo do Tab (o que tem o foco, senão o ativo, senão o primeiro); as setas movem entre eles.
  const idNoTab =
    focoId !== null && idsVisiveis.includes(focoId)
      ? focoId
      : idsVisiveis.includes(idAtivo)
        ? idAtivo
        : (idsVisiveis[0] ?? null);

  function aoTeclarNoCampo(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      menu.current?.querySelector<HTMLButtonElement>("button[data-item-menu]")?.focus();
    }
  }

  return (
    <nav ref={menu} aria-label="Seções de Configurações" onKeyDown={(e) => moverFocoNoMenu(menu.current, e)}>
      <div className="rotulo-painel">Configurações</div>
      <label className="filtro-menu">
        <Search className="icone-sm" strokeWidth={1.75} aria-hidden />
        <input
          type="search"
          placeholder="Filtrar seções"
          aria-label="Filtrar seções"
          value={filtro}
          onChange={(e) => setFiltro(e.target.value)}
          onKeyDown={aoTeclarNoCampo}
        />
      </label>
      {grupos.length === 0 && <p className="legenda">Nenhuma seção com esse nome.</p>}
      {grupos.map((grupo) => (
        <div key={grupo.id} role="group" aria-labelledby={`${prefixo}-${grupo.id}`}>
          <div className="rotulo-grupo-menu" id={`${prefixo}-${grupo.id}`}>
            {grupo.rotulo}
          </div>
          {grupo.itens.map(({ id, rotulo, icone: Icone, abreEmAba }) => {
            const ativo = id === idAtivo;
            return (
              <button
                key={id}
                type="button"
                className="item-painel"
                data-item-menu
                aria-current={ativo ? "true" : undefined}
                tabIndex={id === idNoTab ? 0 : -1}
                onFocus={() => setFocoId(id)}
                onClick={() => (abreEmAba ? aoAbrirAparencia() : aoEscolher(id))}
              >
                <Icone aria-hidden />
                <span>{rotulo}</span>
                {abreEmAba && <ArrowUpRight className="icone-aba-nova" aria-label="abre em uma aba própria" role="img" />}
                {ativo && !abreEmAba && comAlteracoes && (
                  <span className="ponto-alteracao ponto-menu" role="img" aria-label="Alterações não salvas" />
                )}
              </button>
            );
          })}
        </div>
      ))}
    </nav>
  );
}

/** Menu das seções de Segredos (sem grupos), com as mesmas setas de navegação. */
export function MenuSecoesSegredos({
  secaoAtual,
  aoEscolher,
}: {
  secaoAtual: string;
  aoEscolher: (id: string) => void;
}) {
  const menu = useRef<HTMLElement>(null);
  return (
    <nav ref={menu} aria-label="Seções de Segredos" onKeyDown={(e) => moverFocoNoMenu(menu.current, e)}>
      <div className="rotulo-painel">Segredos</div>
      {SECOES_SEGREDOS.map(({ id, rotulo }) => (
        <button
          key={id}
          type="button"
          className="item-painel"
          data-item-menu
          aria-current={secaoAtual === id ? "true" : undefined}
          onClick={() => aoEscolher(id)}
        >
          <ChevronRight aria-hidden />
          <span>{rotulo}</span>
        </button>
      ))}
    </nav>
  );
}
