// Lógica pura das variáveis de agrupamento de uma nota (AIE-70): referências no texto, grupo
// padrão, tipos de dado da prévia e da exportação, validação da nova variável e da senha.
// Sem DOM, window ou @tauri-apps/api. Nenhuma função aqui lê valores secretos.
import type {
  AgrupamentoResumo,
  CampoResumo,
  Sensibilidade,
  TipoValor,
} from "../telas/segredos/apiAgrupamentos";
import { extrairFrontmatter } from "./frontmatter";

/** Referência a um campo de agrupamento no texto da nota. */
export interface ReferenciaGrupo {
  inicio: number;
  fim: number;
  /** Texto exato, como está na nota. */
  bruto: string;
  grupo: string;
  campo: string;
  filtros: string[];
}

const IDENT = "[A-Za-z_][A-Za-z0-9_]{0,63}";
const FILTROS = "((?:\\s*\\|\\s*[A-Za-z_][A-Za-z0-9_]*)*)";
// Mesmas formas aceitas pelo backend (crates/vault/src/sintaxe.rs).
const FONTE_GROUP = `\\{\\{\\s*group\\s*:\\s*(${IDENT})\\s*:\\s*(${IDENT})${FILTROS}\\s*\\}\\}`;
const FONTE_LEGADO = `\\{\\{\\s*(${IDENT})\\.(${IDENT})${FILTROS}\\s*\\}\\}`;

function filtrosDe(texto: string | undefined): string[] {
  return (texto ?? "")
    .split("|")
    .map((f) => f.trim())
    .filter((f) => f !== "");
}

/** Encontra as referências `{{group:G:c}}` e `{{G.c}}` do texto, em ordem e sem sobreposição. */
export function encontrarReferenciasDeGrupo(texto: string): ReferenciaGrupo[] {
  const achadas: ReferenciaGrupo[] = [];
  for (const [fonte, flags] of [
    [FONTE_GROUP, "gi"],
    [FONTE_LEGADO, "g"],
  ] as const) {
    for (const m of texto.matchAll(new RegExp(fonte, flags))) {
      if (fonte === FONTE_LEGADO && m[0].includes(":")) continue;
      achadas.push({
        inicio: m.index,
        fim: m.index + m[0].length,
        bruto: m[0],
        grupo: m[1],
        campo: m[2],
        filtros: filtrosDe(m[3]),
      });
    }
  }
  achadas.sort((a, b) => a.inicio - b.inicio);
  const sem: ReferenciaGrupo[] = [];
  for (const r of achadas) {
    if (sem.length > 0 && r.inicio < sem[sem.length - 1].fim) continue;
    sem.push(r);
  }
  return sem;
}

/** Referência que o painel copia e insere: sempre `{{Grupo.campo}}`, nunca o valor. */
export function referenciaDoCampo(grupo: string, chave: string): string {
  return `{{${grupo}.${chave}}}`;
}

/** Texto do chip: "Grupo · campo", com os filtros depois, se houver. */
export function rotuloDoChip(r: Pick<ReferenciaGrupo, "grupo" | "campo" | "filtros">): string {
  const base = `${r.grupo} · ${r.campo}`;
  return r.filtros.length > 0 ? `${base} | ${r.filtros.join(" | ")}` : base;
}

export const ROTULO_SENSIBILIDADE: Record<Sensibilidade, string> = {
  visivel: "visível",
  dado_pessoal: "dado pessoal",
  token: "token",
};

/** Tipos de dado que a prévia e a exportação podem substituir. */
export const TIPOS_DE_DADO: ReadonlyArray<{
  id: Sensibilidade;
  rotulo: string;
}> = [
  { id: "visivel", rotulo: "Visível" },
  { id: "dado_pessoal", rotulo: "Dado pessoal" },
  { id: "token", rotulo: "Token" },
];

/** Marcados por padrão: todos, menos token. */
export function tiposPadrao(): Sensibilidade[] {
  return ["visivel", "dado_pessoal"];
}

function acharGrupo(agrupamentos: readonly AgrupamentoResumo[], nome: string): AgrupamentoResumo | undefined {
  const alvo = nome.trim().toLowerCase();
  return agrupamentos.find((a) => a.nome.toLowerCase() === alvo);
}

function acharCampo(grupo: AgrupamentoResumo, chave: string): CampoResumo | undefined {
  const alvo = chave.trim().toLowerCase();
  return grupo.campos.find((c) => c.chave.toLowerCase() === alvo);
}

/** Estado visual de um chip. */
export type EstadoChip = "normal" | "sem-valor" | "neutro";

/** Estado do chip de uma referência. Com `agrupamentos` nulo (cofre travado) o chip fica neutro. */
export function estadoDoChip(
  r: Pick<ReferenciaGrupo, "grupo" | "campo" | "filtros">,
  agrupamentos: readonly AgrupamentoResumo[] | null,
): { estado: EstadoChip; dica: string } {
  if (agrupamentos === null) {
    return { estado: "neutro", dica: "Destrave os segredos para validar esta variável" };
  }
  const grupo = acharGrupo(agrupamentos, r.grupo);
  if (!grupo) return { estado: "sem-valor", dica: `Agrupamento "${r.grupo}" não encontrado` };
  const campo = acharCampo(grupo, r.campo);
  if (!campo) return { estado: "sem-valor", dica: `Campo "${r.campo}" não existe em "${grupo.nome}"` };
  if (!campo.preenchido) {
    return { estado: "sem-valor", dica: "Sem valor. Cadastre no card Agrupamento" };
  }
  return { estado: "normal", dica: `${campo.rotulo} (${ROTULO_SENSIBILIDADE[campo.sensibilidade]})` };
}

/** Quantas referências distintas a nota tem (com ou sem filtros diferentes, contam à parte). */
export function referenciasDistintas(texto: string): ReferenciaGrupo[] {
  const vistas = new Set<string>();
  const lista: ReferenciaGrupo[] = [];
  for (const r of encontrarReferenciasDeGrupo(texto)) {
    if (vistas.has(r.bruto)) continue;
    vistas.add(r.bruto);
    lista.push(r);
  }
  return lista;
}

/** Valor da propriedade `agrupamento` do frontmatter, sem aspas nem colchetes. */
export function agrupamentoDaPropriedade(texto: string): string | null {
  const bloco = extrairFrontmatter(texto);
  if (!bloco) return null;
  const linhas = bloco.yaml.split(/\r?\n/);
  for (let i = 0; i < linhas.length; i++) {
    const achado = /^agrupamento\s*:\s*(.*)$/i.exec(linhas[i]);
    if (!achado) continue;
    let valor = achado[1].trim();
    if (valor === "") {
      // Lista em linhas: "- Nome".
      const item = /^\s*-\s*(.+)$/.exec(linhas[i + 1] ?? "");
      valor = item ? item[1].trim() : "";
    }
    const limpar = (v: string) =>
      v
        .trim()
        .replace(/^["']+|["']+$/g, "")
        .replace(/^\[+|\]+$/g, "")
        .replace(/^["']+|["']+$/g, "")
        .trim();
    valor = limpar(limpar(valor).split(",")[0]);
    return valor === "" ? null : valor;
  }
  return null;
}

/**
 * Grupo que o card mostra ao abrir a nota: a propriedade `agrupamento`, depois o primeiro grupo
 * citado no texto, depois a escolha anterior do usuário, depois o primeiro da lista.
 */
export function grupoPadrao(
  texto: string,
  agrupamentos: readonly AgrupamentoResumo[],
  anterior: string | null,
): string | null {
  if (agrupamentos.length === 0) return null;
  const daPropriedade = agrupamentoDaPropriedade(texto);
  const candidatos = [
    daPropriedade,
    encontrarReferenciasDeGrupo(texto)[0]?.grupo ?? null,
    anterior,
  ];
  for (const nome of candidatos) {
    if (nome === null) continue;
    const g = acharGrupo(agrupamentos, nome);
    if (g) return g.nome;
  }
  return agrupamentos[0].nome;
}

/** Quantas referências distintas da nota apontam para campos de um grupo. */
export function contarReferenciasDoGrupo(texto: string, nomeGrupo: string): number {
  const alvo = nomeGrupo.toLowerCase();
  return referenciasDistintas(texto).filter((r) => r.grupo.toLowerCase() === alvo).length;
}

/** Máscara fixa para valores que não aparecem na tela. */
export const MASCARA_VALOR = "••••••••••••";

/** O que o card mostra no lugar do valor: o próprio valor só se for visível. */
export function valorExibido(campo: CampoResumo): { texto: string; mascarado: boolean; vazio: boolean } {
  if (!campo.preenchido) return { texto: "sem valor", mascarado: false, vazio: true };
  if (campo.sensibilidade === "visivel" && campo.valor_visivel !== null) {
    return { texto: campo.valor_visivel, mascarado: false, vazio: false };
  }
  return { texto: MASCARA_VALOR, mascarado: true, vazio: false };
}

/** Situação das referências da nota diante dos tipos de dado escolhidos. */
export interface ResumoSubstituicao {
  /** Referências distintas que serão trocadas pelo valor. */
  trocadas: number;
  /** Referências distintas que ficam como referência (tipo não escolhido). */
  mantidas: number;
  /** Referências sem valor ou inexistentes: impedem a exportação. */
  semValor: string[];
}

export function resumirSubstituicao(
  texto: string,
  agrupamentos: readonly AgrupamentoResumo[],
  tipos: readonly Sensibilidade[],
): ResumoSubstituicao {
  let trocadas = 0;
  let mantidas = 0;
  const semValor: string[] = [];
  for (const r of referenciasDistintas(texto)) {
    const grupo = acharGrupo(agrupamentos, r.grupo);
    const campo = grupo ? acharCampo(grupo, r.campo) : undefined;
    if (!campo) {
      semValor.push(r.bruto);
      continue;
    }
    if (!tipos.includes(campo.sensibilidade)) {
      mantidas++;
      continue;
    }
    if (!campo.preenchido) {
      semValor.push(r.bruto);
      continue;
    }
    trocadas++;
  }
  return { trocadas, mantidas, semValor };
}

/** Variáveis distintas da nota (por chave canônica) de cada tipo de dado. */
export function variaveisPorTipo(
  texto: string,
  agrupamentos: readonly AgrupamentoResumo[],
): Record<Sensibilidade, string[]> {
  const saida: Record<Sensibilidade, string[]> = { visivel: [], dado_pessoal: [], token: [] };
  const vistas = new Set<string>();
  for (const r of encontrarReferenciasDeGrupo(texto)) {
    const grupo = acharGrupo(agrupamentos, r.grupo);
    const campo = grupo ? acharCampo(grupo, r.campo) : undefined;
    if (!grupo || !campo) continue;
    const chave = `${grupo.nome}.${campo.chave}`;
    if (vistas.has(chave)) continue;
    vistas.add(chave);
    saida[campo.sensibilidade].push(campo.chave);
  }
  return saida;
}

/** Linha de apoio de um tipo: "2 variáveis: cnpj, emails" ou "nenhuma variável". */
export function descreverVariaveis(nomes: readonly string[], sufixo = ""): string {
  if (nomes.length === 0) return "Nenhuma variável nesta nota";
  const n = nomes.length === 1 ? "1 variável" : `${nomes.length} variáveis`;
  return `${n}: ${nomes.join(", ")}${sufixo}`;
}

/** Frase do rodapé dos diálogos: "3 de 4 referências serão trocadas e 1 token fica como referência." */
export function fraseSubstituicao(r: ResumoSubstituicao): string {
  const total = r.trocadas + r.mantidas + r.semValor.length;
  if (total === 0) return "A nota não tem variáveis de agrupamento.";
  const base = `${r.trocadas} de ${total} ${total === 1 ? "referência será trocada" : "referências serão trocadas"}`;
  const resto: string[] = [];
  if (r.mantidas > 0) {
    resto.push(`${r.mantidas} ${r.mantidas === 1 ? "fica" : "ficam"} como referência`);
  }
  if (r.semValor.length > 0) {
    resto.push(`${r.semValor.length} sem valor`);
  }
  return resto.length > 0 ? `${base} e ${resto.join(", ")}.` : `${base}.`;
}

// ---- Nova variável ----

export const TIPOS_DE_VALOR: ReadonlyArray<{ id: TipoValor; rotulo: string }> = [
  { id: "texto", rotulo: "Texto" },
  { id: "email", rotulo: "E-mail" },
  { id: "numero", rotulo: "Número" },
  { id: "url", rotulo: "URL" },
  { id: "json", rotulo: "JSON" },
  { id: "senha", rotulo: "Senha" },
];

export interface RascunhoVariavel {
  chave: string;
  rotulo: string;
  tipo: TipoValor;
  sensibilidade: Sensibilidade;
  valor: string;
  descricao: string;
}

export function rascunhoVazio(): RascunhoVariavel {
  return { chave: "", rotulo: "", tipo: "texto", sensibilidade: "visivel", valor: "", descricao: "" };
}

/** Sugere uma chave (minúsculas, números e _) a partir do rótulo. */
export function sugerirChave(rotulo: string): string {
  const base = rotulo
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 64);
  return /^[0-9]/.test(base) ? `_${base}` : base;
}

export interface ErrosVariavel {
  chave?: string;
  rotulo?: string;
  valor?: string;
}

/** Valida o rascunho contra os campos que o grupo já tem. */
export function validarVariavel(r: RascunhoVariavel, grupo: AgrupamentoResumo): ErrosVariavel {
  const erros: ErrosVariavel = {};
  const chave = r.chave.trim();
  if (chave === "") erros.chave = "Informe a chave.";
  else if (!/^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(chave)) {
    erros.chave = "Use letras, números e _, começando por letra ou _ (até 64 caracteres).";
  } else if (grupo.campos.some((c) => c.chave.toLowerCase() === chave.toLowerCase())) {
    erros.chave = `O agrupamento ${grupo.nome} já tem o campo ${chave}.`;
  }
  if (r.rotulo.trim() === "") erros.rotulo = "Informe o rótulo.";
  if (r.valor.trim() === "") erros.valor = "Informe o valor.";
  else if (r.tipo === "json") {
    try {
      JSON.parse(r.valor);
    } catch {
      erros.valor = "O valor não é um JSON válido.";
    }
  } else if (r.tipo === "email" && !/^[^\s@]+@[^\s@]+$/.test(r.valor.trim())) {
    erros.valor = "Informe um e-mail válido.";
  }
  return erros;
}

/** Texto de apoio abaixo da sensibilidade escolhida. */
export function apoioSensibilidade(s: Sensibilidade): string {
  switch (s) {
    case "visivel":
      return "Visível: aparece no painel e a IA também pode ver o valor.";
    case "dado_pessoal":
      return "Dado pessoal: aparece mascarado no painel e a IA nunca recebe o valor.";
    case "token":
      return "Token: aparece mascarado no painel e a IA nunca recebe o valor.";
  }
}

// ---- Exportação ----

export type FormatoExportacao = "docx" | "pdf" | "md" | "txt" | "html";

export const FORMATOS_EXPORTACAO: ReadonlyArray<{ id: FormatoExportacao; rotulo: string }> = [
  { id: "docx", rotulo: "DOCX" },
  { id: "pdf", rotulo: "PDF" },
  { id: "md", rotulo: "MD" },
  { id: "txt", rotulo: "TXT" },
  { id: "html", rotulo: "HTML" },
];

export type ModoSenha = "aleatoria" | "digitada";

export const SENHA_MINIMA = 12;

export type ForcaSenha = "vazia" | "curta" | "fraca" | "media" | "forte";

/** Força da senha digitada: tamanho e variedade de caracteres. */
export function forcaDaSenha(senha: string): ForcaSenha {
  if (senha === "") return "vazia";
  if (senha.length < SENHA_MINIMA) return "curta";
  const classes = [/[a-z]/, /[A-Z]/, /[0-9]/, /[^A-Za-z0-9]/].filter((r) => r.test(senha)).length;
  if (senha.length >= 16 && classes >= 3) return "forte";
  if (classes >= 3 || senha.length >= 20) return "media";
  return "fraca";
}

export const ROTULO_FORCA: Record<ForcaSenha, string> = {
  vazia: "",
  curta: "Curta",
  fraca: "Fraca",
  media: "Média",
  forte: "Forte",
};

export interface EstadoExportacao {
  formato: FormatoExportacao;
  protegerComSenha: boolean;
  modoSenha: ModoSenha;
  senha: string;
  /** A senha aleatória foi copiada para a área de transferência. */
  senhaCopiada: boolean;
  pastaDestino: string | null;
  /** Referências sem valor impedem a exportação. */
  referenciasSemValor: number;
  tiposEscolhidos: number;
}

/** Diz se o botão Exportar libera e, se não, o motivo (também usado como dica no diálogo). */
export function podeExportar(e: EstadoExportacao): { pode: boolean; motivo: string | null } {
  if (e.referenciasSemValor > 0) {
    return {
      pode: false,
      motivo: "Cadastre o valor das variáveis sem valor para exportar.",
    };
  }
  if (e.pastaDestino === null || e.pastaDestino.trim() === "") {
    return { pode: false, motivo: "Escolha a pasta de destino." };
  }
  if (e.protegerComSenha) {
    if (e.modoSenha === "aleatoria") {
      if (e.senha === "") return { pode: false, motivo: "Gere a senha." };
      if (!e.senhaCopiada) return { pode: false, motivo: "Copie a senha para liberar a exportação." };
    } else if (e.senha.length < SENHA_MINIMA) {
      return { pode: false, motivo: `A senha precisa ter pelo menos ${SENHA_MINIMA} caracteres.` };
    }
  }
  return { pode: true, motivo: e.protegerComSenha && e.modoSenha === "aleatoria" ? "Senha copiada. Você já pode exportar." : null };
}

/** Nome do arquivo exportado: título da nota e grupo. */
export function nomeDoArquivoExportado(titulo: string, grupo: string | null): string {
  const base = titulo.trim() === "" ? "Nota" : titulo.trim();
  return grupo ? `${base} - ${grupo}` : base;
}

/** Título da nota a partir do caminho (sem a pasta e sem ".md"). */
export function tituloDoCaminho(caminho: string): string {
  const nome = caminho.slice(Math.max(caminho.lastIndexOf("/"), caminho.lastIndexOf("\\")) + 1);
  return nome.replace(/\.md$/i, "");
}

/** Cria o texto de uma pasta de destino "…\Saída" para exibir, encurtando o começo. */
export function caminhoCurto(caminho: string, max = 48): string {
  if (caminho.length <= max) return caminho;
  return `…${caminho.slice(caminho.length - (max - 1))}`;
}

// ---- Prévia visual ----

/** Troca as referências do texto pelos valores da prévia (só para exibição; nunca grava a nota). */
export function aplicarPrevia(texto: string, valores: ReadonlyMap<string, string>): string {
  let saida = "";
  let cursor = 0;
  for (const r of encontrarReferenciasDeGrupo(texto)) {
    saida += texto.slice(cursor, r.inicio);
    saida += valores.get(r.bruto) ?? r.bruto;
    cursor = r.fim;
  }
  return saida + texto.slice(cursor);
}

/** Frase do card durante a prévia: "3 referências trocadas na tela, 1 mantida". */
export function frasePrevia(trocadas: number, mantidas: number): string {
  const t = `${trocadas} ${trocadas === 1 ? "referência trocada" : "referências trocadas"} na tela`;
  return mantidas > 0 ? `${t}, ${mantidas} ${mantidas === 1 ? "mantida" : "mantidas"}` : t;
}
