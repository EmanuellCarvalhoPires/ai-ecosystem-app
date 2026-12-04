import {
  Bot,
  Database,
  Download,
  FileArchive,
  FileText,
  FolderGit2,
  FolderSearch,
  Puzzle,
  Kanban,
  Keyboard,
  KeyRound,
  LayoutTemplate,
  Mic,
  Palette,
  ScrollText,
  ShieldCheck,
  Sparkles,
  StickyNote,
  Terminal,
  type LucideIcon,
} from "lucide-react";
import { IconeBuscaIa } from "../telas/busca/IconeBuscaIa";

/** Id do item que abre a tela Aparência (uma aba própria, não uma seção de Configurações). */
export const ID_APARENCIA = "aparencia";

/** Um item do menu de Configurações: seção da tela ou o atalho para a Aparência. */
export interface ItemMenuConfiguracao {
  /** Id da seção (os mesmos de `SECOES_CONFIGURACAO`) ou `ID_APARENCIA`. */
  id: string;
  /** Rótulo curto do menu. */
  rotulo: string;
  /** Título do cabeçalho da seção. */
  titulo: string;
  /** Uma frase, em linguagem simples, do que a seção faz. */
  descricao: string;
  icone: LucideIcon;
  /** Outras palavras que o filtro do menu reconhece. */
  palavras: string;
  /** O item abre outra aba em vez de trocar a seção. */
  abreEmAba?: boolean;
}

export interface GrupoMenuConfiguracao {
  id: string;
  rotulo: string;
  itens: readonly ItemMenuConfiguracao[];
}

export const GRUPOS_CONFIGURACAO: readonly GrupoMenuConfiguracao[] = [
  {
    id: "agentes-e-servicos",
    rotulo: "Agentes e serviços",
    itens: [
      {
        id: "cfg-agentes",
        rotulo: "Agentes e tools",
        titulo: "Agentes e tools",
        descricao:
          "Em quais programas de IA (Claude Code e Antigravity) o app está conectado e quais avisos automáticos (hooks) ele instala neles.",
        icone: Bot,
        palavras: "claude antigravity gemini hook conexão mcp apontar uso limite resposta paginação tokens",
      },
      {
        id: "cfg-busca",
        rotulo: "Busca com IA",
        titulo: "Busca com IA",
        descricao:
          "A IA local que procura nas suas pastas e responde citando as fontes: modelo, Claude Code e Antigravity, índice do computador e internet.",
        icone: IconeBuscaIa,
        palavras: "ia local modelo llama qwen chat buscar computador índice internet claude antigravity cli chave token",
      },
      {
        id: "cfg-animacoes",
        rotulo: "Animações",
        titulo: "Animações",
        descricao:
          "Controla as animações visuais de agentes no Kanban e a pílula flutuante para cada categoria de tool MCP.",
        icone: Sparkles,
        palavras: "animações kanban pílula mcp tools busca notas scripts api",
      },
      {
        id: "cfg-logs",
        rotulo: "Logs",
        titulo: "Logs",
        descricao: "Como as conversas com a IA viram notas de log no cofre.",
        icone: ScrollText,
        palavras: "conversas reconciliar sessões hooks observar",
      },
      {
        id: "cfg-scripts",
        rotulo: "Scripts",
        titulo: "Scripts",
        descricao:
          "Quais scripts a IA pode rodar, a sincronização de skills e o perfil Sobre mim enviado no início da sessão.",
        icone: Terminal,
        palavras: "skills perfil sobre mim interpretadores python node timeout hook início",
      },
    ],
  },
  {
    id: "modulos",
    rotulo: "Módulos",
    itens: [
      {
        id: "cfg-catalogo-modulos",
        rotulo: "Catálogo de módulos",
        titulo: "Catálogo de módulos",
        descricao:
          "Módulos opcionais do app: ver o que está instalado, consultar o catálogo quando você pedir e instalar um pacote local.",
        icone: Puzzle,
        palavras: "módulos opcionais catálogo instalar zip atualizar desinstalar entrevista sha",
      },
      {
        id: "cfg-kanban",
        rotulo: "Kanban",
        titulo: "Kanban",
        descricao: "Onde ficam os cards dos quadros e qual usuário aparece como ativo.",
        icone: Kanban,
        palavras: "quadros cards usuário pasta",
      },
      {
        id: "cfg-moldes",
        rotulo: "Moldes",
        titulo: "Moldes",
        descricao: "Opções dos moldes (templates) de notas: pasta, datas, imagens e o que fazer quando o arquivo já existe.",
        icone: LayoutTemplate,
        palavras: "templates modelos datas imagens base64 colisão",
      },
      {
        id: "cfg-sticky",
        rotulo: "Sticky Notes e Foco",
        titulo: "Sticky Notes e Foco",
        descricao: "Onde ficam as notas, como as janelas flutuantes abrem e o aviso do timer do Foco.",
        icone: StickyNote,
        palavras: "notas adesivas janelas flutuantes foco timer notificação pasta captura widget",
      },
      {
        id: "cfg-indice",
        rotulo: "Índice do cofre",
        titulo: "Índice do cofre",
        descricao: "Estado da busca: quantas notas e arquivos o app já leu para achar o que você procura.",
        icone: Database,
        palavras: "busca índice indexar notas",
      },
    ],
  },
  {
    id: "seguranca",
    rotulo: "Segurança",
    itens: [
      {
        id: "cfg-politicas",
        rotulo: "Políticas",
        titulo: "Políticas",
        descricao: "Regras para permitir, pedir aprovação ou negar o uso de cada tool pelos agentes de IA.",
        icone: ShieldCheck,
        palavras: "regras permitir negar aprovar aprovação tools",
      },
      {
        id: "cfg-seguranca",
        rotulo: "Segurança e senha",
        titulo: "Segurança e senha",
        descricao: "Troca a senha que destrava o app e gera o código de recuperação.",
        icone: KeyRound,
        palavras: "senha código recuperação trocar destravar",
      },
    ],
  },
  {
    id: "geral",
    rotulo: "Geral",
    itens: [
      {
        id: "cfg-caminhos-cofre",
        rotulo: "Caminhos do cofre",
        titulo: "Caminhos padrão do cofre",
        descricao:
          "Pastas relativas dentro do cofre usadas pelos módulos. Criadas apenas sob demanda, ao gravar o primeiro arquivo.",
        icone: FolderSearch,
        palavras: "pastas cofre projetos logs anexos perfil sobre mim jira caminhos",
      },
      {
        id: "cfg-pastas-indexadas",
        rotulo: "Pastas indexadas",
        titulo: "Pastas indexadas",
        descricao: "Pastas do computador, fora do cofre, que o app indexa para a busca das IAs achar arquivos nelas.",
        icone: FolderSearch,
        palavras: "indexar índice computador pc busca externa código gitignore",
      },
      {
        id: "cfg-pastas-projeto",
        rotulo: "Pastas de projeto",
        titulo: "Pastas de projeto",
        descricao: "Onde o app também procura quando uma busca não acha nada no cofre.",
        icone: FolderGit2,
        palavras: "repositórios git busca código",
      },
      {
        id: "cfg-atalhos",
        rotulo: "Atalhos",
        titulo: "Atalhos",
        descricao: "Teclas que funcionam no app e no editor de notas.",
        icone: Keyboard,
        palavras: "teclado teclas ctrl",
      },
      {
        id: "cfg-ditado",
        rotulo: "Ditado por voz",
        titulo: "Ditado por voz",
        descricao:
          "Ditar em qualquer campo de texto do app: com o Handy (transcrição por IA local) ou sem IA, pelo ditado do Windows.",
        icone: Mic,
        palavras: "voz ditar ditado transcrição transcrever microfone fala handy whisper windows win+h",
      },
      {
        id: "cfg-documentacao",
        rotulo: "Documentação",
        titulo: "Documentação das tools",
        descricao: "Atualiza a lista de tools nos arquivos de instrução das IAs (CLAUDE.md, GEMINI.md e a referência do cofre).",
        icone: FileText,
        palavras: "catálogo instruções claude gemini referência",
      },
      {
        id: "cfg-atualizacao",
        rotulo: "Atualização",
        titulo: "Atualização",
        descricao: "Instala uma build nova do app pelo instalador: o app fecha, atualiza e reabre sozinho.",
        icone: Download,
        palavras: "atualizar instalador build versão setup reinstalar",
      },
      {
        id: "cfg-relatorio",
        rotulo: "Relatório de uso",
        titulo: "Relatório de uso",
        descricao:
          "O que o app guarda neste computador para medir o uso e os benefícios, o interruptor da coleta e a exportação do zip.",
        icone: FileArchive,
        palavras: "relatório métricas tokens economia bugs exportar zip coleta privacidade",
      },
      {
        id: ID_APARENCIA,
        rotulo: "Aparência",
        titulo: "Aparência",
        descricao: "Tema, modo claro ou escuro e trechos de CSS. Abre em uma aba própria.",
        icone: Palette,
        palavras: "tema claro escuro cores css",
        abreEmAba: true,
      },
    ],
  },
];

/** Todos os itens do menu, na ordem em que aparecem. */
export const ITENS_MENU_CONFIGURACAO: readonly ItemMenuConfiguracao[] = GRUPOS_CONFIGURACAO.flatMap((g) => g.itens);

/** Item do menu pelo id. */
export function itemDoMenu(id: string): ItemMenuConfiguracao | undefined {
  return ITENS_MENU_CONFIGURACAO.find((i) => i.id === id);
}

/** Grupo que contém o item. */
export function grupoDoItem(id: string): GrupoMenuConfiguracao | undefined {
  return GRUPOS_CONFIGURACAO.find((g) => g.itens.some((i) => i.id === id));
}

function normalizar(texto: string): string {
  return texto
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
}

/** Grupos só com os itens que combinam com o termo (rótulo, descrição ou palavras-chave). */
export function filtrarMenu(termo: string): GrupoMenuConfiguracao[] {
  const alvo = normalizar(termo.trim());
  if (alvo === "") return [...GRUPOS_CONFIGURACAO];
  return GRUPOS_CONFIGURACAO.map((g) => ({
    ...g,
    itens: g.itens.filter((i) => normalizar(`${i.rotulo} ${i.titulo} ${i.descricao} ${i.palavras}`).includes(alvo)),
  })).filter((g) => g.itens.length > 0);
}

/**
 * Índice do item que recebe o foco ao apertar uma tecla de navegação no menu:
 * setas movem (com volta ao início/fim), Home e End vão às pontas. Outras teclas: null.
 */
export function proximoIndiceMenu(total: number, atual: number, tecla: string): number | null {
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
