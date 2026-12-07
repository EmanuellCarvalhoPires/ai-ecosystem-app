import { useCallback, useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import {
  Blocks,
  FileOutput,
  Import,
  KeyRound,
  Layers,
  Lock,
  LockOpen,
  Search,
  Send,
  Server,
  ShieldCheck,
  SlidersHorizontal,
  type LucideIcon,
} from "lucide-react";
import { estadoSegredos, EVENTO_ESTADO, type EstadoSegredos } from "../../api";
import { useEventoTauri } from "../../estado/armazem";
import "../../estilos/segredos.css";

export interface ItemMenuEnvironmentKeys {
  id: string;
  rotulo: string;
  tituloCabecalho: string;
  icone: LucideIcon;
  palavras: string;
  chaveContagem?: "segredos" | "valores" | "agrupamentos" | "instancias" | "tools_api";
}

export interface GrupoMenuEnvironmentKeys {
  id: string;
  rotulo: string;
  itens: readonly ItemMenuEnvironmentKeys[];
}

export const GRUPOS_ENVIRONMENT_KEYS: readonly GrupoMenuEnvironmentKeys[] = [
  {
    id: "visao-geral",
    rotulo: "Visão geral",
    itens: [
      {
        id: "seg-estado",
        rotulo: "Visão geral",
        tituloCabecalho: "Environment Keys — Visão geral",
        icone: ShieldCheck,
        palavras: "estado resumo inicio painel cofre",
      },
    ],
  },
  {
    id: "cofre-variaveis",
    rotulo: "Cofre de variáveis",
    itens: [
      {
        id: "seg-segredos",
        rotulo: "Segredos",
        tituloCabecalho: "Environment Keys — Segredos",
        icone: KeyRound,
        palavras: "segredos credenciais tokens chaves basic bearer header env senhas",
        chaveContagem: "segredos",
      },
      {
        id: "seg-valores",
        rotulo: "Values",
        tituloCabecalho: "Environment Keys — Values",
        icone: SlidersHorizontal,
        palavras: "valores variaveis texto url email json",
        chaveContagem: "valores",
      },
      {
        id: "seg-agrupamentos",
        rotulo: "Agrupamentos",
        tituloCabecalho: "Environment Keys — Agrupamentos",
        icone: Layers,
        palavras: "grupos tipos empresa pessoa dados pessoais credenciais",
        chaveContagem: "agrupamentos",
      },
      {
        id: "seg-gerar-documento",
        rotulo: "Gerar documento",
        tituloCabecalho: "Environment Keys — Gerar documento",
        icone: FileOutput,
        palavras: "gerar documento modelo template preencher html md txt json docx xlsx pdf 7z senha",
      },
    ],
  },
  {
    id: "catalogo-migracao",
    rotulo: "Catálogo e migração",
    itens: [
      {
        id: "seg-tools",
        rotulo: "Catálogo de API",
        tituloCabecalho: "Environment Keys — Catálogo de API",
        icone: Blocks,
        palavras: "catalogo tools pacotes mcp api atlassian trello",
        chaveContagem: "tools_api",
      },
      {
        id: "seg-instancias",
        rotulo: "Instâncias",
        tituloCabecalho: "Environment Keys — Instâncias",
        icone: Server,
        palavras: "servicos contas notas atlassian jira bitbucket trello",
        chaveContagem: "instancias",
      },
      {
        id: "seg-requests",
        rotulo: "Requests HTTP",
        tituloCabecalho: "Environment Keys — Requests HTTP",
        icone: Send,
        palavras: "requisicoes http endpoints metodos modelos",
      },
      {
        id: "seg-importar",
        rotulo: "Importar do plugin",
        tituloCabecalho: "Environment Keys — Importar do plugin",
        icone: Import,
        palavras: "importar plugin vault.enc credenciais environment keys",
      },
    ],
  },
];

export const ITENS_ENVIRONMENT_KEYS: readonly ItemMenuEnvironmentKeys[] =
  GRUPOS_ENVIRONMENT_KEYS.flatMap((g) => g.itens);

/** Título padronizado para o cabeçalho da tela (`ScreenHeader`) de cada seção. */
export function tituloCabecalhoEnvironmentKeys(secaoId: string): string {
  const item = ITENS_ENVIRONMENT_KEYS.find((i) => i.id === secaoId);
  return item ? item.tituloCabecalho : "Environment Keys";
}

function normalizar(texto: string): string {
  return texto
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
}

/** Filtra grupos e seções ignorando acentos e maiúsculas. */
export function filtrarSecoesEnvironmentKeys(termo: string): GrupoMenuEnvironmentKeys[] {
  const alvo = normalizar(termo.trim());
  if (alvo === "") return [...GRUPOS_ENVIRONMENT_KEYS];
  return GRUPOS_ENVIRONMENT_KEYS.map((grupo) => ({
    ...grupo,
    itens: grupo.itens.filter((item) =>
      normalizar(`${item.rotulo} ${item.tituloCabecalho} ${item.palavras} ${item.id}`).includes(alvo),
    ),
  })).filter((grupo) => grupo.itens.length > 0);
}

/** Calcula o próximo índice focado na lista com ↑, ↓, Home e End. */
export function proximoIndiceMenuEnvKeys(total: number, atual: number, tecla: string): number | null {
  if (total <= 0) return null;
  switch (tecla) {
    case "ArrowDown":
      return atual < 0 ? 0 : (atual + 1) % total;
    case "ArrowUp":
      return atual < 0 ? total - 1 : (atual - 1 + total) % total;
    case "Home":
      return 0;
    case "End":
      return total - 1;
    default:
      return null;
  }
}

function moverFocoNoMenu(menu: HTMLElement | null, e: KeyboardEvent<HTMLElement>): void {
  if (menu === null) return;
  const botoes = Array.from(menu.querySelectorAll<HTMLButtonElement>("button[data-item-menu]"));
  const atual = botoes.indexOf(document.activeElement as HTMLButtonElement);
  // Só age com o foco num item: Home e End no campo de filtro permanecem edição de texto.
  if (atual < 0) return;
  const proximo = proximoIndiceMenuEnvKeys(botoes.length, atual, e.key);
  if (proximo === null) return;
  e.preventDefault();
  const alvo = botoes[proximo];
  alvo?.focus();
  alvo?.scrollIntoView({ block: "nearest" });
}

/** Menu lateral agrupado do módulo Environment Keys, com busca rápida, status do cofre e navegação por teclado. */
export function MenuEnvironmentKeys({
  secaoAtual,
  aoEscolher,
}: {
  secaoAtual: string;
  aoEscolher: (id: string) => void;
}) {
  const prefixo = useId().replace(/[^A-Za-z0-9_-]/g, "");
  const menu = useRef<HTMLElement>(null);
  const [filtro, setFiltro] = useState("");
  const [focoId, setFocoId] = useState<string | null>(null);
  const [estado, setEstado] = useState<EstadoSegredos | null>(null);

  const atualizarEstado = useCallback(async () => {
    try {
      const est = await estadoSegredos();
      setEstado(est);
    } catch {
      // Sem backend disponível (ex.: ambiente isolado); mantém o menu funcional.
    }
  }, []);

  useEffect(() => {
    void atualizarEstado();
  }, [atualizarEstado]);

  useEventoTauri(EVENTO_ESTADO, () => {
    void atualizarEstado();
  });

  const grupos = filtrarSecoesEnvironmentKeys(filtro);
  const idsVisiveis = grupos.flatMap((g) => g.itens.map((i) => i.id));
  const idNoTab =
    focoId !== null && idsVisiveis.includes(focoId)
      ? focoId
      : idsVisiveis.includes(secaoAtual)
        ? secaoAtual
        : (idsVisiveis[0] ?? null);

  function aoTeclarNoCampo(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      const primeiro = menu.current?.querySelector<HTMLButtonElement>("button[data-item-menu]");
      primeiro?.focus();
      primeiro?.scrollIntoView({ block: "nearest" });
    }
  }

  return (
    <nav
      ref={menu}
      className="painel-modulo menu-env-keys"
      aria-label="Seções do Environment Keys"
      onKeyDown={(e) => moverFocoNoMenu(menu.current, e)}
    >
      <div className="painel-modulo-cabecalho menu-env-keys-cabecalho">
        <span className="rotulo-painel">Environment Keys</span>
        {estado !== null && (
          <span
            className={
              estado.aberto
                ? "menu-env-keys-status menu-env-keys-status-aberto"
                : "menu-env-keys-status menu-env-keys-status-travado"
            }
            role="status"
          >
            {estado.aberto ? (
              <LockOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
            ) : (
              <Lock className="icone-sm" strokeWidth={1.75} aria-hidden />
            )}
            <span>{estado.aberto ? "Aberto" : "Travado"}</span>
          </span>
        )}
      </div>

      <div className="painel-modulo-ferramentas" role="search">
        <label className="filtro-menu menu-env-keys-busca">
          <Search className="icone-sm" strokeWidth={1.75} aria-hidden />
          <input
            type="search"
            placeholder="Filtrar seções..."
            aria-label="Filtrar seções"
            value={filtro}
            onChange={(e) => setFiltro(e.target.value)}
            onKeyDown={aoTeclarNoCampo}
          />
        </label>
      </div>

      <div className="painel-modulo-lista">
        {grupos.length === 0 && <p className="legenda">Nenhuma seção com esse nome.</p>}
        {grupos.map((grupo) => (
          <div key={grupo.id} role="group" aria-labelledby={`${prefixo}-${grupo.id}`}>
            <div className="rotulo-grupo-menu menu-env-keys-grupo" id={`${prefixo}-${grupo.id}`}>
              <span>{grupo.rotulo}</span>
              <span className="menu-env-keys-contagem">{grupo.itens.length}</span>
            </div>
            {grupo.itens.map(({ id, rotulo, icone: Icone, chaveContagem }) => {
              const ativo = id === secaoAtual;
              const contagem =
                estado?.aberto && chaveContagem ? estado[chaveContagem] : null;
              return (
                <button
                  key={id}
                  type="button"
                  className="item-painel menu-env-keys-item"
                  data-item-menu
                  aria-current={ativo ? "true" : undefined}
                  tabIndex={id === idNoTab ? 0 : -1}
                  onFocus={() => setFocoId(id)}
                  onClick={() => aoEscolher(id)}
                >
                  <Icone className="icone-md" strokeWidth={1.75} aria-hidden />
                  <span className="menu-env-keys-item-rotulo">{rotulo}</span>
                  {contagem !== null && (
                    <span className="menu-env-keys-badge" aria-label={`${contagem} itens`}>
                      {contagem}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        ))}
      </div>
    </nav>
  );
}
