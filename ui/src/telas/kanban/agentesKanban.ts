/** Identificadores de modelo suportados na seleção pré-envio de agentes. */
export type IdModeloAgente = "opus" | "sonnet" | "haiku";

/** Identificadores de nível de esforço suportados na seleção pré-envio. */
export type IdEsforcoAgente = "low" | "medium" | "high" | "xhigh" | "max";

/** Metadados de um modelo exibido antes do disparo da demanda. */
export interface ModeloAgente {
  id: IdModeloAgente;
  nome: string;
  resumo: string;
}

/** Metadados de um nível de esforço exibido antes do disparo da demanda. */
export interface EsforcoAgente {
  id: IdEsforcoAgente;
  rotulo: string;
}

/** Configuração escolhida pelo usuário antes de enviar uma demanda a um agente. */
export interface ConfiguracaoAgente {
  modelo: IdModeloAgente;
  esforco: IdEsforcoAgente;
}

/** Modelos disponíveis na seleção antes de enviar ao Claude Code Desktop. */
export const MODELOS_AGENTE: readonly ModeloAgente[] = [
  { id: "opus", nome: "Opus", resumo: "Mais capaz" },
  { id: "sonnet", nome: "Sonnet", resumo: "Equilibrado" },
  { id: "haiku", nome: "Haiku", resumo: "Rápido" },
];

/** Níveis de esforço disponíveis antes de enviar ao Claude Code Desktop. */
export const ESFORCOS_AGENTE: readonly EsforcoAgente[] = [
  { id: "low", rotulo: "low" },
  { id: "medium", rotulo: "medium" },
  { id: "high", rotulo: "high" },
  { id: "xhigh", rotulo: "xhigh" },
  { id: "max", rotulo: "max" },
];

/** Padrões pré-selecionados na abertura do popover de envio. */
export const MODELO_AGENTE_PADRAO: IdModeloAgente = "opus";
export const ESFORCO_AGENTE_PADRAO: IdEsforcoAgente = "high";

/** Provedor de agente externo compatível com envio de demandas do Kanban. */
export interface ProvedorAgente {
  id: string;
  nome: string;
  disponivel: boolean;
}

/** Registro extensível de agentes disponíveis no dropdown "Agents". */
export const PROVEDORES_AGENTES: readonly ProvedorAgente[] = [
  { id: "claude-code-desktop", nome: "Claude Code Desktop", disponivel: true },
];

/** Retorna o rótulo legível de um modelo de agente configurado. */
export function rotuloModeloAgente(idModelo: IdModeloAgente): string {
  const modelo = MODELOS_AGENTE.find((m) => m.id === idModelo);
  if (!modelo) {
    throw new Error(`Modelo de agente inválido: ${idModelo}.`);
  }
  return modelo.nome;
}

/** Valida e devolve a configuração completa com nomes legíveis. */
function resolverConfiguracaoAgente(config: ConfiguracaoAgente): {
  nomeModelo: string;
  esforco: IdEsforcoAgente;
} {
  const nomeModelo = rotuloModeloAgente(config.modelo);
  const esforcoExiste = ESFORCOS_AGENTE.some((e) => e.id === config.esforco);
  if (!esforcoExiste) {
    throw new Error(`Nível de esforço inválido: ${config.esforco}.`);
  }
  return { nomeModelo, esforco: config.esforco };
}

/**
 * Prefixa o prompt com a orientação de modelo e esforço escolhidos para a execução
 * no Claude Code Desktop (cuja URL claude://code/new não aceita parâmetros nativos
 * para modelo/esforço).
 */
export function formatarPromptComConfiguracao(
  promptBase: string,
  config: ConfiguracaoAgente,
): string {
  const { nomeModelo, esforco } = resolverConfiguracaoAgente(config);
  return `[Configuração escolhida para Claude Code Desktop — selecione na tela antes de rodar: Modelo ${nomeModelo} | Esforço ${esforco}]\n\n${promptBase}`;
}

/** Monta a mensagem de aviso exibida após acionar o deep link do agente. */
export function montarAvisoDisparoAgente(
  nomeProvedor: string,
  config: ConfiguracaoAgente,
): string {
  const { nomeModelo, esforco } = resolverConfiguracaoAgente(config);
  return `Abrindo demanda no ${nomeProvedor}. Selecione Modelo ${nomeModelo} e Esforço ${esforco} na tela do Desktop.`;
}

/** Botões "Agents" cujo texto pode ser editado nas Configurações. */
export type AlvoAgente = "ticket" | "coluna" | "board";

/** Variável que o usuário pode usar no texto do prompt, trocada na hora do envio. */
export interface VariavelPrompt {
  nome: string;
  descricao: string;
  exemplo: string;
}

/** Tamanho máximo de cada prompt (igual ao limite validado no núcleo). */
export const LIMITE_PROMPT_AGENTE = 4000;

/** Textos padrão do app: o que o botão envia quando nada foi personalizado. */
export const PROMPTS_PADRAO: Record<AlvoAgente, string> = {
  ticket:
    "Execute a demanda desse ticket {chave} ({caminho_ticket}) seguindo a skill trabalhar-com-kanban: invoque a skill antes de começar e siga o passo a passo dela. Use a tool MCP kanban_get_ticket para buscar as informações completas, o Contexto e Regras e as skills do ticket. Ao iniciar a execução, mova o ticket para \"Em Andamento\" com a tool MCP kanban_update_ticket e, ao concluir, comente \"O que foi implementado:\" com kanban_add_comment e mova-o para \"Concluído\".",
  coluna:
    "Execute as demandas dos tickets da coluna {coluna} do Board {board} ({caminho_board}) seguindo a skill trabalhar-com-kanban: invoque a skill antes de começar e siga o passo a passo dela. Respeite rigorosamente a ordem dos cards na coluna (campo position, de 1 em diante, do topo para a base). Use as tools MCP kanban_get_column (ou kanban_get_board) e kanban_get_ticket para buscar as informações, o Contexto e Regras e as skills de cada ticket. Antes de despachar os tickets para subagentes, execute a skill grill-me para todos os tickets que estiverem com a skill grill-me ativa e grave as respostas das entrevistas nos comentários de cada respectivo ticket usando a tool MCP kanban_add_comment. Só depois de concluir e registrar as entrevistas, prossiga com o despacho e a execução dos tickets pelos subagentes na ordem position, instruindo cada subagente a seguir a skill trabalhar-com-kanban (mover o ticket para \"Em Andamento\" ao iniciar, comentar \"O que foi implementado:\" e mover para \"Concluído\" ao concluir, usando as tools MCP kanban_update_ticket e kanban_add_comment). Ao concluir a coluna inteira, faça uma única vez a pergunta final da skill sobre instalador, executável ou build.",
  board:
    "Execute todas as demandas dos tickets do board {board} ({caminho_board}) seguindo a skill trabalhar-com-kanban: invoque a skill antes de começar e siga o passo a passo dela. Respeite o workflow estabelecido pela nomenclatura das colunas do board, a ordem das colunas e a ordem dos cards dentro de cada coluna (campo position, de 1 em diante, do topo para a base). Use as tools MCP kanban_get_board e kanban_get_ticket para consultar o quadro e as informações, o Contexto e Regras e as skills de cada ticket. Antes de despachar os tickets para subagentes, execute a skill grill-me para todos os tickets que estiverem com a skill grill-me ativa e grave as respostas das entrevistas nos comentários de cada respectivo ticket usando a tool MCP kanban_add_comment. Só depois de concluir e registrar as entrevistas, prossiga com o despacho e a execução dos tickets pelos subagentes na ordem das colunas e no campo position de cada coluna, instruindo cada subagente a seguir a skill trabalhar-com-kanban (mover o ticket para \"Em Andamento\" ao iniciar, comentar \"O que foi implementado:\" e mover para \"Concluído\" ao concluir, usando as tools MCP kanban_update_ticket e kanban_add_comment). Ao concluir o board inteiro, faça uma única vez a pergunta final da skill sobre instalador, executável ou build.",
};

const VAR_BOARD: VariavelPrompt = { nome: "board", descricao: "Título do board", exemplo: "Projeto" };
const VAR_CAMINHO_BOARD: VariavelPrompt = {
  nome: "caminho_board",
  descricao: "Caminho da nota do board no cofre",
  exemplo: "Quadros/Projeto.md",
};

/** Variáveis aceitas em cada prompt, com um valor de exemplo para a prévia. */
export const VARIAVEIS_PROMPT: Record<AlvoAgente, readonly VariavelPrompt[]> = {
  ticket: [
    { nome: "chave", descricao: "Chave do ticket (ou o título, se não tiver chave)", exemplo: "PRJ-12" },
    { nome: "titulo", descricao: "Título do ticket", exemplo: "Ajustar integração" },
    { nome: "caminho_ticket", descricao: "Caminho da nota do ticket no cofre", exemplo: "Quadros/Cards/PRJ-12.md" },
    VAR_BOARD,
    VAR_CAMINHO_BOARD,
  ],
  coluna: [{ nome: "coluna", descricao: "Nome da coluna", exemplo: "Em Progresso" }, VAR_BOARD, VAR_CAMINHO_BOARD],
  board: [VAR_BOARD, VAR_CAMINHO_BOARD],
};

/** Textos personalizados vindos da configuração; ausente ou vazio usa o padrão do app. */
export interface ModelosPromptAgente {
  ticket?: string | null;
  coluna?: string | null;
  board?: string | null;
}

const PADRAO_VARIAVEL = /\{([a-z_]+)\}/g;

/** Troca cada {variavel} conhecida pelo valor em uma só passagem; as desconhecidas ficam como estão. */
export function renderizarPrompt(modelo: string, valores: Record<string, string>): string {
  return modelo.replace(PADRAO_VARIAVEL, (trecho, nome: string) =>
    Object.prototype.hasOwnProperty.call(valores, nome) ? valores[nome] : trecho,
  );
}

/** Nomes de {variavel} usadas no texto que o prompt do alvo não oferece (sem repetir). */
export function variaveisDesconhecidas(modelo: string, alvo: AlvoAgente): string[] {
  const aceitas = new Set(VARIAVEIS_PROMPT[alvo].map((v) => v.nome));
  const achadas = Array.from(modelo.matchAll(PADRAO_VARIAVEL), (m) => m[1]);
  return Array.from(new Set(achadas.filter((nome) => !aceitas.has(nome))));
}

/** Confere o texto de um prompt antes de salvar. Devolve a mensagem do problema ou null. */
export function validarModeloPrompt(modelo: string, alvo: AlvoAgente): string | null {
  if (modelo.trim() === "") {
    return "O texto não pode ficar vazio. Use Restaurar padrão para voltar ao texto original.";
  }
  if (modelo.length > LIMITE_PROMPT_AGENTE) {
    return `O texto passa de ${LIMITE_PROMPT_AGENTE} caracteres.`;
  }
  const desconhecidas = variaveisDesconhecidas(modelo, alvo);
  if (desconhecidas.length > 0) {
    const lista = desconhecidas.map((n) => `{${n}}`).join(", ");
    return `Variável não reconhecida: ${lista}. Veja a lista de variáveis abaixo do campo.`;
  }
  return null;
}

/** Valores de exemplo de cada variável, para mostrar a prévia nas Configurações. */
export function valoresDeExemplo(alvo: AlvoAgente): Record<string, string> {
  return Object.fromEntries(VARIAVEIS_PROMPT[alvo].map((v) => [v.nome, v.exemplo]));
}

function modeloEfetivo(alvo: AlvoAgente, modelos?: ModelosPromptAgente): string {
  const personalizado = modelos?.[alvo];
  return personalizado && personalizado.trim() !== "" ? personalizado : PROMPTS_PADRAO[alvo];
}

/** Dados de ticket ou card legado para montar o prompt dedicado. */
export interface AlvoPromptTicket {
  chave?: string | null;
  titulo: string;
  caminhoTicket?: string | null;
  caminhoQuadro?: string | null;
  tituloQuadro?: string | null;
}

/** Dados de coluna para montar o prompt dedicado. */
export interface AlvoPromptColuna {
  nomeColuna: string;
  tituloQuadro: string;
  caminhoQuadro: string;
}

/** Dados de quadro para montar o prompt dedicado. */
export interface AlvoPromptBoard {
  tituloQuadro: string;
  caminhoQuadro: string;
}

/** Monta o prompt de execução para um ticket com nota `.md` ou para um card legado. */
export function montarPromptTicket(alvo: AlvoPromptTicket, modelos?: ModelosPromptAgente): string {
  const caminhoTicket = alvo.caminhoTicket?.trim() ?? "";
  if (caminhoTicket) {
    const identificador = alvo.chave?.trim() || alvo.titulo.trim() || caminhoTicket;
    const caminhoBoard = alvo.caminhoQuadro?.trim() ?? "";
    return renderizarPrompt(modeloEfetivo("ticket", modelos), {
      chave: identificador,
      titulo: alvo.titulo.trim(),
      caminho_ticket: caminhoTicket,
      board: alvo.tituloQuadro?.trim() || caminhoBoard,
      caminho_board: caminhoBoard,
    });
  }

  const textoCard = alvo.titulo.trim() || "Card sem título";
  const caminhoQuadro = alvo.caminhoQuadro?.trim() ?? "";
  const nomeQuadro = alvo.tituloQuadro?.trim() || caminhoQuadro || "Kanban";
  const referenciaQuadro = caminhoQuadro ? `${nomeQuadro} (${caminhoQuadro})` : nomeQuadro;
  return `Execute a demanda do card "${textoCard}" do board ${referenciaQuadro}. Use a tool MCP kanban_get_board para buscar as informações do quadro e localizar esse card.`;
}

/** Monta o prompt de execução para todos os tickets de uma coluna específica. */
export function montarPromptColuna(alvo: AlvoPromptColuna, modelos?: ModelosPromptAgente): string {
  const caminhoQuadro = alvo.caminhoQuadro.trim();
  return renderizarPrompt(modeloEfetivo("coluna", modelos), {
    coluna: alvo.nomeColuna.trim(),
    board: alvo.tituloQuadro.trim() || caminhoQuadro,
    caminho_board: caminhoQuadro,
  });
}

/** Monta o prompt de execução para o quadro inteiro respeitando o workflow das colunas. */
export function montarPromptBoard(alvo: AlvoPromptBoard, modelos?: ModelosPromptAgente): string {
  const caminhoQuadro = alvo.caminhoQuadro.trim();
  return renderizarPrompt(modeloEfetivo("board", modelos), {
    board: alvo.tituloQuadro.trim() || caminhoQuadro,
    caminho_board: caminhoQuadro,
  });
}

/** Monta o deep link nativo do provedor escolhido com parâmetros codificados. */
export function montarUriAgente(
  idProvedor: string,
  prompt: string,
  pastaCofre: string,
  config?: ConfiguracaoAgente,
): string {
  const provedor = PROVEDORES_AGENTES.find((p) => p.id === idProvedor && p.disponivel);
  if (!provedor) {
    throw new Error(`Provedor de agente indisponível: ${idProvedor}.`);
  }

  const promptFinal = config ? formatarPromptComConfiguracao(prompt, config) : prompt;

  if (provedor.id === "claude-code-desktop") {
    return `claude://code/new?q=${encodeURIComponent(promptFinal)}&folder=${encodeURIComponent(pastaCofre)}`;
  }

  throw new Error(`Esquema de URI não configurado para o agente: ${provedor.nome}.`);
}
