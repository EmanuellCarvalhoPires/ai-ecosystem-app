// Tradução das mensagens de erro da prévia de moldes. O backend responde em inglês (o texto
// serve também às ferramentas de IA); aqui as mensagens conhecidas viram português.

/** Nome em português de um tipo de campo, para as mensagens de erro. */
const TIPOS_PT: Record<string, string> = {
  string: "texto",
  number: "número",
  boolean: "sim/não",
  date: "data",
  table: "tabela",
  image: "imagem",
  list: "lista",
  object: "objeto",
};

function tipoPt(tipo: string): string {
  return TIPOS_PT[tipo] ?? tipo;
}

/** Traduz uma linha de erro de um campo ou do molde. */
function traduzirLinhaPrevia(linha: string): string {
  let m = /^Field "([^"]+)" \((\w+)\) is required(?:: (.*))?$/.exec(linha);
  if (m) {
    const detalhe = m[3] ? ` (${m[3].replace(/\.$/, "")})` : "";
    return `O campo "${m[1]}" (${tipoPt(m[2])}) é obrigatório${detalhe}.`;
  }
  m = /^Field "([^"]+)" \((\w+)\): must be a number, got (.*?)\.?$/.exec(linha);
  if (m) return `O campo "${m[1]}" deve ser um número; recebi ${m[3]}.`;
  m = /^Field "([^"]+)" \((\w+)\): must be true or false, got (.*?)\.?$/.exec(linha);
  if (m) return `O campo "${m[1]}" deve ser sim ou não; recebi ${m[3]}.`;
  m = /^Field "([^"]+)" \((\w+)\): must be (text|a list|an object), got (.*?)\.?$/.exec(linha);
  if (m) {
    const esperado = m[3] === "text" ? "um texto" : m[3] === "a list" ? "uma lista" : "um objeto";
    return `O campo "${m[1]}" deve ser ${esperado}; recebi ${m[4]}.`;
  }
  m = /^Field "([^"]+)" \((\w+)\): (.*?)\.?$/.exec(linha);
  if (m) return `Valor inválido no campo "${m[1]}" (${tipoPt(m[2])}): ${m[3]}.`;
  m = /^target_path does not compile: (.*)$/.exec(linha);
  if (m) return `O caminho de destino do molde tem um erro: ${m[1]}`;
  m = /^The template body does not compile: (.*)$/.exec(linha);
  if (m) return `O corpo do molde tem um erro: ${m[1]}`;
  if (/^target_path must be a non-empty text/.test(linha)) return "O caminho de destino do molde não pode ficar vazio.";
  if (/^"data" must be a JSON object/.test(linha)) return "Os dados do formulário não estão no formato esperado.";
  return linha;
}

/** Limpa stack traces ou blocos JSON crus para nunca vazar texto técnico bruto na UI. */
function limparTextoTecnico(texto: string): string {
  const semStack = texto
    .split(/\r?\n/)
    .filter((linha) => !/^\s+at\s+/.test(linha))
    .join("\n")
    .trim();

  if (!semStack) {
    return "Ocorreu um erro interno ao montar a prévia deste molde.";
  }

  // Se o texto inteiro for um JSON cru (objeto ou array), substitui por mensagem humana.
  if (
    (semStack.startsWith("{") && semStack.endsWith("}")) ||
    (semStack.startsWith("[") && semStack.endsWith("]"))
  ) {
    try {
      const analisado = JSON.parse(semStack) as { message?: unknown; error?: unknown };
      if (typeof analisado?.message === "string" && analisado.message.trim()) {
        return limparTextoTecnico(analisado.message.trim());
      }
      if (typeof analisado?.error === "string" && analisado.error.trim()) {
        return limparTextoTecnico(analisado.error.trim());
      }
      return "Os dados informados não puderam ser processados pelo molde.";
    } catch {
      // Não é JSON válido, segue o fluxo normal.
    }
  }

  return semStack;
}

/**
 * Extrai o nome técnico de um campo citado na mensagem de erro da prévia, quando existir,
 * para permitir focar diretamente o campo com o botão "Ir para o campo".
 */
export function extrairCampoDeErroPrevia(erro: string): string | null {
  const matchIngles = /Field "([^"]+)"/.exec(erro);
  if (matchIngles) return matchIngles[1];
  const matchPtAspas = /campo "([^"]+)"/i.exec(erro);
  if (matchPtAspas) return matchPtAspas[1];
  const matchPtSimples = /O campo ([a-zA-Z0-9_-]+) (?:precisa|não|deve)/i.exec(erro);
  if (matchPtSimples) return matchPtSimples[1];
  return null;
}

/**
 * Mensagem da prévia em português. Mensagens conhecidas são traduzidas; as demais ganham um
 * prefixo em português e têm stack traces/JSON crus removidos.
 */
export function mensagemPreviaPtBr(erro: string): string {
  const texto = limparTextoTecnico(erro);
  const m = /^The data does not match the template "[^"]*"\. Fix and try again:\n([\s\S]*?)(?:\nCall get_template_schema[^\n]*)?$/.exec(
    texto,
  );
  if (m) {
    const linhas = m[1]
      .split("\n")
      .map((l) => l.replace(/^- /, "").trim())
      .filter((l) => l !== "")
      .map(traduzirLinhaPrevia);
    return `Corrija o formulário para ver a prévia:\n${linhas.map((l) => `- ${l}`).join("\n")}`;
  }
  const traduzida = traduzirLinhaPrevia(texto);
  if (traduzida !== texto) return traduzida;
  if (/[áàâãéêíóôõúç]/i.test(texto)) return texto;
  return `Não foi possível gerar a prévia. Detalhe técnico: ${texto}`;
}
