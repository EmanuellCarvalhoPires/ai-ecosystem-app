import type { ComponentType } from "react";
import { Bookmark, Calendar, Folder, Search, Tags, X } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { ArvoreArquivos } from "../arquivos/ArvoreArquivos";
import { CHAVE_EXPANDIDAS, comPastaExpandida, type PedidoDestaqueArvore } from "../arquivos/arvore";
import type { DestinoNota } from "../editor/registroEditores";
import { PainelBusca } from "../navegacao/PainelBusca";
import { PainelFavoritos } from "../navegacao/PainelFavoritos";
import { PainelTags } from "../navegacao/PainelTags";
import { ListaBugsPainel } from "../telas/relatorio/ListaBugsPainel";
import { PainelEsquerdoGit } from "../git/PainelEsquerdoGit";
import { ListaSessoesPainel } from "../telas/sessoes/ListaSessoesPainel";
import { ListaStickyPainel } from "../telas/sticky-notes/ListaStickyPainel";
import { ListaTemplatesPainel } from "../telas/templates/ListaTemplatesPainel";
import { MenuEnvironmentKeys } from "../telas/segredos/MenuEnvironmentKeys";
import { proximaAba } from "./BarraAbas";
import type { VisaoPainel } from "./estadoCasca";
import { MenuSecoesConfiguracao } from "./MenuSecoes";
import { SECOES_CONFIGURACAO, SECOES_SEGREDOS, type IdModulo } from "./modulos";
import { definirSecao, irParaSecaoConfiguracao, useSecaoAtiva } from "./secoesTela";

const PAINEIS_SIMPLES_MODULO: Partial<Record<IdModulo, ComponentType>> = {
  git: PainelEsquerdoGit,
  sessoes: ListaSessoesPainel,
  stickynotes: ListaStickyPainel,
  templates: ListaTemplatesPainel,
  relatorio: ListaBugsPainel,
};

const IDS_SECOES_CONFIGURACAO = SECOES_CONFIGURACAO.map((s) => s.id);
const IDS_SECOES_SEGREDOS = SECOES_SEGREDOS.map((s) => s.id);

/** Último trecho de um caminho do Windows ou POSIX. */
export function nomeDaPasta(caminho: string | null): string | null {
  if (caminho === null) return null;
  const partes = caminho.split(/[\\/]/).filter((p) => p.length > 0);
  return partes[partes.length - 1] ?? null;
}

/** Data compacta no formato dd/mm para a pílula da nota diária. */
function dataHojeCompacta(agora = new Date()): string {
  const dia = String(agora.getDate()).padStart(2, "0");
  const mes = String(agora.getMonth() + 1).padStart(2, "0");
  return `${dia}/${mes}`;
}

/** Botões das visões do painel, na ordem da faixa. */
const VISOES: readonly { id: VisaoPainel; rotulo: string; icone: LucideIcon }[] = [
  { id: "arquivos", rotulo: "Arquivos", icone: Folder },
  { id: "busca", rotulo: "Busca", icone: Search },
  { id: "favoritos", rotulo: "Favoritos", icone: Bookmark },
  { id: "tags", rotulo: "Tags", icone: Tags },
];

/** Painel esquerdo: seções de Configurações ou, nos demais módulos, as visões do cofre. */
export function PainelEsquerdo({
  ativo,
  aoAbrir,
  visao,
  aoMudarVisao,
  pastaCofre,
  arquivoAtivo,
  pedidoRevelar,
  pedidoFocoBusca,
  pedidoDestaque,
  pedidoConsulta,
  notaAtiva,
  aoAbrirNota,
  aoAbrirArquivo,
  aoRenomeado,
  aoExcluido,
  aoAbrirHistorico,
  aoNotaDiaria,
  aoErro,
  erro,
}: {
  ativo: IdModulo | null;
  aoAbrir: (id: IdModulo) => void;
  /** Visão escolhida do painel. */
  visao: VisaoPainel;
  aoMudarVisao: (visao: VisaoPainel) => void;
  /** Caminho absoluto da pasta do cofre no sistema de arquivos. */
  pastaCofre: string | null;
  /** Caminho do arquivo (nota ou outro) da aba ativa, se houver. */
  arquivoAtivo: string | null;
  /** Contador: cada aumento revela o arquivo ativo na árvore. */
  pedidoRevelar: number;
  /** Contador: cada aumento leva o foco ao campo da Busca. */
  pedidoFocoBusca: number;
  /** AIE-72: a IA pediu para mostrar um arquivo ou pasta na árvore. */
  pedidoDestaque: PedidoDestaqueArvore | null;
  /** AIE-72: a IA pediu para escrever este texto no campo da Busca. */
  pedidoConsulta: { texto: string; n: number } | null;
  /** Caminho da nota da aba ativa; null se a aba ativa não é nota. */
  notaAtiva: string | null;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoAbrirArquivo: (caminho: string, novaAba?: boolean) => void;
  aoRenomeado: (de: string, para: string, ehPasta: boolean) => void;
  aoExcluido: (caminho: string, ehPasta: boolean) => void;
  aoAbrirHistorico?: (caminho: string) => void;
  /** Abre a nota diária do dia. */
  aoNotaDiaria: () => void;
  aoErro: (mensagem: string | null) => void;
  erro: string | null;
}) {
  const secaoConfiguracao = useSecaoAtiva("configuracoes", IDS_SECOES_CONFIGURACAO);
  const secaoSegredos = useSecaoAtiva("segredos", IDS_SECOES_SEGREDOS);

  async function escolherSecao(id: string) {
    // Com alterações não salvas, o app pergunta antes de trocar; "continuar editando" mantém tudo como está.
    if (!(await irParaSecaoConfiguracao(id, secaoConfiguracao))) return;
    if (ativo !== "configuracoes") aoAbrir("configuracoes");
  }

  if (ativo === "segredos") {
    return <MenuEnvironmentKeys secaoAtual={secaoSegredos} aoEscolher={(id) => definirSecao("segredos", id)} />;
  }

  if (ativo === "configuracoes" || ativo === "aparencia") {
    return (
      <MenuSecoesConfiguracao
        secaoAtual={secaoConfiguracao}
        aparenciaAtiva={ativo === "aparencia"}
        aoEscolher={(id) => void escolherSecao(id)}
        aoAbrirAparencia={() => aoAbrir("aparencia")}
      />
    );
  }

  const PainelModuloSimples = ativo !== null ? PAINEIS_SIMPLES_MODULO[ativo] : undefined;
  if (PainelModuloSimples !== undefined) {
    return <PainelModuloSimples />;
  }

  const hoje = new Date();
  const dataCompacta = dataHojeCompacta(hoje);

  return (
    <>
      <div className="visoes-painel">
        <div
          className="visoes-abas"
          role="tablist"
          aria-label="Visões do painel"
          onKeyDown={(evento) => {
            // Uma parada de Tab na faixa; as setas trocam de visão.
            const atual = VISOES.findIndex((v) => v.id === visao);
            const destino = proximaAba(VISOES.length, atual, evento.key);
            if (destino === null) return;
            evento.preventDefault();
            aoMudarVisao(VISOES[destino].id);
            evento.currentTarget.querySelectorAll<HTMLElement>('[role="tab"]')[destino]?.focus();
          }}
        >
          {VISOES.map(({ id, rotulo, icone: Icone }) => (
            <button
              key={id}
              type="button"
              role="tab"
              className="visao-botao"
              aria-selected={visao === id}
              tabIndex={visao === id ? 0 : -1}
              aria-label={rotulo}
              title={rotulo}
              onClick={() => aoMudarVisao(id)}
            >
              <Icone aria-hidden />
            </button>
          ))}
        </div>
        <button
          type="button"
          className="visao-botao visao-nota-diaria"
          aria-label={`Nota diária (${dataCompacta})`}
          title={`Abrir a nota de hoje (${hoje.toLocaleDateString("pt-BR")})`}
          onClick={aoNotaDiaria}
        >
          <Calendar aria-hidden />
          <span className="visao-nota-diaria-data">{dataCompacta}</span>
        </button>
      </div>
      {/* Logo abaixo das abas: no fim do painel o erro ficava fora da tela. */}
      {erro !== null && (
        <div className="painel-erro" role="alert">
          <span>{erro}</span>
          <button type="button" className="botao-painel" aria-label="Dispensar o aviso" onClick={() => aoErro(null)}>
            <X aria-hidden />
          </button>
        </div>
      )}
      {visao === "arquivos" ? (
        <ArvoreArquivos
          pastaCofre={pastaCofre}
          arquivoAtivo={arquivoAtivo}
          pedidoRevelar={pedidoRevelar}
          pedidoDestaque={pedidoDestaque}
          aoAbrirArquivo={aoAbrirArquivo}
          aoRenomeado={aoRenomeado}
          aoExcluido={aoExcluido}
          aoAbrirHistorico={aoAbrirHistorico}
          aoErro={aoErro}
        />
      ) : visao === "busca" ? (
        <PainelBusca pedidoFoco={pedidoFocoBusca} pedidoConsulta={pedidoConsulta} aoAbrirNota={aoAbrirNota} />
      ) : visao === "favoritos" ? (
        <PainelFavoritos
          notaAtiva={notaAtiva}
          aoAbrirArquivo={aoAbrirArquivo}
          aoAbrirPasta={(pasta) => {
            // A árvore lê as pastas expandidas ao montar: grava a pasta e troca para a visão Arquivos.
            try {
              localStorage.setItem(CHAVE_EXPANDIDAS, comPastaExpandida(localStorage.getItem(CHAVE_EXPANDIDAS), pasta));
            } catch {
              // Sem armazenamento: a árvore abre como estava.
            }
            aoMudarVisao("arquivos");
          }}
        />
      ) : (
        <PainelTags aoAbrirNota={aoAbrirNota} />
      )}
    </>
  );
}
