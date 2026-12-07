// Lógica pura do formulário de moldes: valores iniciais, montagem do JSON `data`
// e conferência dos campos obrigatórios. Sem DOM, para ser testada em Vitest.

/** Especificação de um campo do molde (igual ao JSON do schema). */
export interface EspecDeCampo {
  name: string;
  type: "string" | "number" | "boolean" | "date" | "table" | "image" | "list" | "object";
  required: boolean;
  description?: string | null;
  columns?: string[] | null;
  default?: unknown;
}

/** Schema de um molde (igual ao JSON de `molde_schema`). */
export interface SchemaDeMolde {
  id: string;
  description: string;
  targetPath?: string | null;
  collisionRule: string;
  fields: EspecDeCampo[];
  example: Record<string, unknown>;
  notes: string[];
}

/**
 * Valor de um campo no formulário: texto bruto (string, number, date, image,
 * list e object), booleano (boolean) ou matriz de células (table).
 */
export type ValorCampo = string | boolean | string[][];

/** Resultado de montar os dados: o objeto `data` ou a mensagem de erro. */
export type ResultadoDados = { dados: Record<string, unknown> } | { erro: string };

/** Colunas de um campo de tabela. */
function colunasDe(campo: EspecDeCampo): string[] {
  return campo.columns ?? [];
}

/** Linha de tabela vazia, com uma célula por coluna. */
function linhaVazia(campo: EspecDeCampo): string[] {
  return colunasDe(campo).map(() => "");
}

/** Texto de uma célula vinda do default. */
function textoDaCelula(valor: unknown): string {
  if (valor === null || valor === undefined) return "";
  return typeof valor === "object" ? JSON.stringify(valor) : String(valor);
}

/** Valor inicial de um campo, usando o `default` do schema quando há. */
function valorInicial(campo: EspecDeCampo): ValorCampo {
  const padrao = campo.default;
  const temPadrao = padrao !== undefined && padrao !== null;
  switch (campo.type) {
    case "boolean":
      return temPadrao && padrao === true;
    case "table": {
      if (Array.isArray(padrao) && padrao.length > 0) {
        const colunas = colunasDe(campo);
        const linhas = padrao
          .filter((l): l is Record<string, unknown> => typeof l === "object" && l !== null && !Array.isArray(l))
          .map((l) => colunas.map((c) => textoDaCelula(l[c])));
        if (linhas.length > 0) return linhas;
      }
      return [linhaVazia(campo)];
    }
    case "list":
      return Array.isArray(padrao) ? padrao.map((i) => textoDaCelula(i)).join("\n") : temPadrao ? String(padrao) : "";
    case "object":
      return temPadrao ? (typeof padrao === "string" ? padrao : JSON.stringify(padrao, null, 2)) : "";
    default:
      return temPadrao ? String(padrao) : "";
  }
}

/** Valores iniciais do formulário, um por campo do schema. */
export function valoresIniciais(schema: SchemaDeMolde): Record<string, ValorCampo> {
  const valores: Record<string, ValorCampo> = {};
  for (const campo of schema.fields) valores[campo.name] = valorInicial(campo);
  return valores;
}

/** Texto de um valor, vazio quando o valor não é texto. */
function comoTexto(valor: ValorCampo | undefined): string {
  return typeof valor === "string" ? valor.trim() : "";
}

/** Linhas de tabela de um valor, vazias quando o valor não é uma matriz. */
function comoMatriz(valor: ValorCampo | undefined): string[][] {
  return Array.isArray(valor) ? valor : [];
}

/** Itens de uma lista digitada: linhas aparadas e não vazias. */
function itensDaLista(texto: string): string[] {
  return texto
    .split(/\r?\n/)
    .map((linha) => linha.trim())
    .filter((linha) => linha.length > 0);
}

/** Linhas da tabela como objetos { coluna: célula }, sem as linhas vazias. */
function linhasDaTabela(campo: EspecDeCampo, valor: ValorCampo | undefined): Record<string, string>[] {
  const colunas = colunasDe(campo);
  const linhas: Record<string, string>[] = [];
  for (const celulas of comoMatriz(valor)) {
    const linha: Record<string, string> = {};
    let algumaCelula = false;
    colunas.forEach((coluna, i) => {
      const texto = (celulas[i] ?? "").trim();
      if (texto.length > 0) algumaCelula = true;
      linha[coluna] = texto;
    });
    if (algumaCelula) linhas.push(linha);
  }
  return linhas;
}

/**
 * Monta o JSON `data` das tools a partir dos valores do formulário. Campos
 * vazios não entram. Um boolean obrigatório entra sempre (true ou false, pois
 * desmarcado também é uma resposta); um opcional só entra marcado.
 */
export function montarDados(schema: SchemaDeMolde, valores: Record<string, ValorCampo>): ResultadoDados {
  const dados: Record<string, unknown> = {};
  for (const campo of schema.fields) {
    const valor = valores[campo.name];
    switch (campo.type) {
      case "string":
      case "image":
      case "date": {
        const texto = comoTexto(valor);
        if (texto.length > 0) dados[campo.name] = texto;
        break;
      }
      case "number": {
        const texto = comoTexto(valor);
        if (texto.length === 0) break;
        const numero = Number(texto.replace(",", "."));
        if (Number.isNaN(numero)) return { erro: `O campo ${campo.name} precisa ser um número.` };
        dados[campo.name] = numero;
        break;
      }
      case "boolean": {
        const marcado = valor === true;
        if (marcado || campo.required) dados[campo.name] = marcado;
        break;
      }
      case "list": {
        const itens = itensDaLista(typeof valor === "string" ? valor : "");
        if (itens.length > 0) dados[campo.name] = itens;
        break;
      }
      case "table": {
        const linhas = linhasDaTabela(campo, valor);
        if (linhas.length > 0) dados[campo.name] = linhas;
        break;
      }
      case "object": {
        const texto = comoTexto(valor);
        if (texto.length === 0) break;
        try {
          dados[campo.name] = JSON.parse(texto) as unknown;
        } catch {
          return { erro: `O campo ${campo.name} não é um JSON válido.` };
        }
        break;
      }
    }
  }
  return { dados };
}

/** Nomes dos campos obrigatórios que ficariam sem valor. */
export function camposFaltando(schema: SchemaDeMolde, valores: Record<string, ValorCampo>): string[] {
  const faltando: string[] = [];
  for (const campo of schema.fields) {
    if (!campo.required) continue;
    const valor = valores[campo.name];
    let vazio: boolean;
    switch (campo.type) {
      case "boolean":
        // Desmarcado é uma resposta válida: o campo sempre tem valor.
        vazio = false;
        break;
      case "list":
        vazio = itensDaLista(typeof valor === "string" ? valor : "").length === 0;
        break;
      case "table":
        vazio = linhasDaTabela(campo, valor).length === 0;
        break;
      default:
        vazio = comoTexto(valor).length === 0;
    }
    if (vazio) faltando.push(campo.name);
  }
  return faltando;
}

/**
 * Indica se o usuário já alterou algum campo do formulário em relação aos valores
 * iniciais do molde (para pedir confirmação antes de limpar ou trocar de molde).
 */
export function formularioMoldeModificado(
  schema: SchemaDeMolde | null,
  valores: Record<string, ValorCampo>,
): boolean {
  if (schema === null) return false;
  const iniciais = valoresIniciais(schema);
  for (const campo of schema.fields) {
    const atual = valores[campo.name];
    const inicial = iniciais[campo.name];
    if (Array.isArray(atual) && Array.isArray(inicial)) {
      if (JSON.stringify(atual) !== JSON.stringify(inicial)) return true;
    } else if (atual !== inicial) {
      return true;
    }
  }
  return false;
}

/**
 * Orientação amigável em pt-BR para o painel de prévia quando ainda faltam campos
 * obrigatórios a preencher.
 */
export function mensagemCamposObrigatoriosPrevia(faltando: string[]): string {
  if (faltando.length === 0) return "";
  if (faltando.length === 1) {
    return `Preencha o campo obrigatório para ver a prévia: ${faltando[0]}.`;
  }
  return `Preencha os campos obrigatórios para ver a prévia: ${faltando.join(", ")}.`;
}

const PALAVRAS_ACENTUADAS: Readonly<Record<string, string>> = {
  acao: "ação",
  acoes: "ações",
  analise: "análise",
  anotacoes: "anotações",
  apos: "após",
  area: "área",
  ate: "até",
  categoria: "categoria",
  codigo: "código",
  conclusao: "conclusão",
  conteudo: "conteúdo",
  criterio: "critério",
  criterios: "critérios",
  decisao: "decisão",
  decisoes: "decisões",
  dependencias: "dependências",
  descricao: "descrição",
  diagnostico: "diagnóstico",
  duvida: "dúvida",
  duvidas: "dúvidas",
  entregavel: "entregável",
  entregaveis: "entregáveis",
  exercicio: "exercício",
  historico: "histórico",
  horario: "horário",
  informacao: "informação",
  informacoes: "informações",
  ja: "já",
  modulo: "módulo",
  nao: "não",
  numero: "número",
  observacao: "observação",
  observacoes: "observações",
  padrao: "padrão",
  pagina: "página",
  pendencias: "pendências",
  periodo: "período",
  proximo: "próximo",
  proximos: "próximos",
  publico: "público",
  referencia: "referência",
  referencias: "referências",
  relatorio: "relatório",
  responsavel: "responsável",
  responsaveis: "responsáveis",
  restricao: "restrição",
  restricoes: "restrições",
  reuniao: "reunião",
  secao: "seção",
  sessao: "sessão",
  situacao: "situação",
  so: "só",
  solucao: "solução",
  sumario: "sumário",
  titulo: "título",
  topico: "tópico",
  topicos: "tópicos",
  usuario: "usuário",
  versao: "versão",
  visao: "visão",
};

const SIGLAS_MAIUSCULAS = new Set(["api", "csv", "html", "ia", "id", "json", "pdf", "sql", "url"]);

/**
 * Converte a chave técnica de um campo (snake_case, kebab-case ou camelCase) em rótulo legível
 * em português em sentence case (ex.: `o_que_ja_foi_tentado` → `O que já foi tentado`).
 */
export function rotuloCampoMolde(nome: string): string {
  const bruto = nome.trim();
  if (!bruto) return "";
  const partes = bruto
    .replace(/([a-z0-9\u00C0-\u024F])([A-Z])/g, "$1 $2")
    .replace(/[_-]+/g, " ")
    .trim()
    .split(/\s+/)
    .filter(Boolean);

  if (partes.length === 0) return bruto;

  return partes
    .map((parte, indice) => {
      const limpa = parte.toLowerCase();
      if (SIGLAS_MAIUSCULAS.has(limpa)) return limpa.toUpperCase();
      const palavra = PALAVRAS_ACENTUADAS[limpa] ?? limpa;
      if (indice === 0) {
        return palavra.charAt(0).toUpperCase() + palavra.slice(1);
      }
      return palavra;
    })
    .join(" ");
}

/** Propriedade simples extraída do frontmatter YAML da prévia. */
export interface PropriedadePrevia {
  chave: string;
  valor: string;
}

/**
 * Separa o frontmatter YAML inicial (`--- ... ---`) do corpo Markdown da prévia,
 * para que a aba de visualização renderize propriedades de forma limpa e o texto em GFM.
 */
export function separarFrontmatterPrevia(markdown: string): {
  propriedades: PropriedadePrevia[];
  corpo: string;
} {
  const match = /^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n([\s\S]*))?$/.exec(markdown);
  if (!match) {
    return { propriedades: [], corpo: markdown };
  }

  const linhas = match[1].split(/\r?\n/);
  const propriedades: PropriedadePrevia[] = [];

  for (const linha of linhas) {
    const itemLista = /^\s*-\s+(.*)$/.exec(linha);
    if (itemLista && propriedades.length > 0) {
      const ultima = propriedades[propriedades.length - 1];
      const item = itemLista[1].trim();
      ultima.valor = ultima.valor ? `${ultima.valor}, ${item}` : item;
      continue;
    }

    const par = /^([A-Za-z0-9_.\-\u00C0-\u024F ]+?)\s*:\s*(.*)$/.exec(linha);
    if (par) {
      propriedades.push({
        chave: par[1].trim(),
        valor: par[2].trim(),
      });
    }
  }

  return {
    propriedades,
    corpo: (match[2] ?? "").replace(/^\r?\n+/, ""),
  };
}

const PREPOSICOES_TITULO = new Set(["a", "as", "com", "da", "das", "de", "do", "dos", "e", "em", "na", "nas", "no", "nos", "o", "os", "ou", "para", "por", "sem"]);

/**
 * Converte o identificador técnico de um molde em título legível (ex.: `nota_reuniao` → `Nota de Reunião`).
 */
export function tituloMolde(id: string): string {
  const base = rotuloCampoMolde(id);
  if (!base) return "";
  return base
    .split(/\s+/)
    .map((palavra, indice) => {
      if (SIGLAS_MAIUSCULAS.has(palavra.toLowerCase())) return palavra.toUpperCase();
      if (indice > 0 && PREPOSICOES_TITULO.has(palavra.toLowerCase())) {
        return palavra.toLowerCase();
      }
      return palavra.charAt(0).toUpperCase() + palavra.slice(1);
    })
    .join(" ");
}

/** Progresso dos campos obrigatórios do formulário. */
export function resumoObrigatorios(
  schema: SchemaDeMolde,
  valores: Record<string, ValorCampo>,
): { preenchidos: number; total: number; faltando: string[] } {
  const total = schema.fields.filter((f) => f.required).length;
  const faltando = camposFaltando(schema, valores);
  const preenchidos = Math.max(0, total - faltando.length);
  return { preenchidos, total, faltando };
}

/**
 * Valida erros de formato por campo (número inválido ou JSON inválido em objeto),
 * retornando um mapa `{ nomeDoCampo: mensagemEmPtBr }`.
 */
export function validarCamposFormulario(
  schema: SchemaDeMolde,
  valores: Record<string, ValorCampo>,
): Record<string, string> {
  const erros: Record<string, string> = {};
  for (const campo of schema.fields) {
    const valor = valores[campo.name];
    if (campo.type === "number") {
      const texto = comoTexto(valor);
      if (texto.length > 0 && Number.isNaN(Number(texto.replace(",", ".")))) {
        erros[campo.name] = `O campo ${rotuloCampoMolde(campo.name)} precisa ser um número.`;
      }
    } else if (campo.type === "object") {
      const texto = comoTexto(valor);
      if (texto.length > 0) {
        try {
          JSON.parse(texto);
        } catch {
          erros[campo.name] = `O campo ${rotuloCampoMolde(campo.name)} precisa ser um JSON válido.`;
        }
      }
    }
  }
  return erros;
}

function slugBasico(texto: string): string {
  return texto
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

/**
 * Formata o caminho de destino do molde sem expor sintaxe Liquid crua (`{{ ... }}` ou `{% ... %}`).
 * Usa o destino já resolvido pela prévia quando disponível; caso contrário, substitui variáveis
 * pelos valores digitados ou por marcadores legíveis.
 */
export function formatarDestinoCalculado(
  targetPathTemplate: string | null | undefined,
  previaTargetPath: string | null | undefined,
  valores: Record<string, ValorCampo>,
): string {
  const resolvido = previaTargetPath?.trim();
  if (resolvido) return resolvido;

  const modelo = targetPathTemplate?.trim();
  if (!modelo) return "";

  const semBlocos = modelo.replace(/\{%[\s\S]*?%\}/g, "");
  const substituido = semBlocos.replace(/\{\{\s*([^}]+?)\s*\}\}/g, (_, expressao: string) => {
    const partes = expressao.split("|").map((p) => p.trim());
    const chaveBruta = (partes[0] ?? "").replace(/^data\./, "").trim();
    const usaSlug = partes.slice(1).some((f) => /slug/i.test(f));
    const valorBruto = valores[chaveBruta];

    if (typeof valorBruto === "string" && valorBruto.trim().length > 0) {
      const limpo = valorBruto.trim();
      return usaSlug ? slugBasico(limpo) || limpo : limpo;
    }

    const rotulo = rotuloCampoMolde(chaveBruta || "valor").toLowerCase();
    return `<${rotulo}>`;
  });

  return substituido.replace(/\s{2,}/g, " ").trim();
}

/** Rótulo amigável e tom semântico para a regra de colisão do molde. */
export function rotuloRegraColisao(regra: string | null | undefined): {
  texto: string;
  tom: "info" | "aviso" | "neutro";
} {
  const normalizada = (regra ?? "").trim().toLowerCase();
  if (normalizada === "rename" || normalizada === "auto_rename" || normalizada === "number") {
    return { texto: "Se existir, cria (2)", tom: "info" };
  }
  if (normalizada === "overwrite" || normalizada === "replace") {
    return { texto: "Sobrescreve se existir", tom: "aviso" };
  }
  if (normalizada === "error" || normalizada === "fail" || normalizada === "skip") {
    return { texto: "Não sobrescreve", tom: "neutro" };
  }
  return { texto: "Se existir, cria (2)", tom: "info" };
}

const NOMES_TIPOS_CAMPO_PT: Readonly<Record<EspecDeCampo["type"], string>> = {
  string: "Texto",
  number: "Número",
  boolean: "Sim/Não",
  date: "Data",
  table: "Tabela",
  image: "Imagem",
  list: "Lista",
  object: "Objeto JSON",
};

/** Nome legível em português de um tipo de campo do molde. */
export function nomeTipoCampoPtBr(tipo: EspecDeCampo["type"]): string {
  return NOMES_TIPOS_CAMPO_PT[tipo] ?? tipo;
}
