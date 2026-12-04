// Núcleo das referências do Environment Keys (AIE-53), sem CodeMirror nem React: usado pelo
// editor de notas, pelo editor de texto e pelos campos simples (descrição e comentários do card,
// valores do painel de propriedades). Nenhum valor é lido ou exibido: só nomes, rótulos, tipos,
// sensibilidade e descrições.
//
// Formas aceitas (o backend resolve as mesmas, em crates/vault):
//   {{secret:Nome}}  {{basic:Nome}}  {{bearer:Nome}}  {{value:Nome}}
//   {{group:Grupo:campo | filtro}}   e a forma antiga {{Grupo.campo | filtro}}
import type { SegredoResumo, ValorResumo } from "../api";
import { listarSegredos, listarValores } from "../api";
import {
  listarAgrupamentos,
  type AgrupamentoResumo,
  type CampoResumo,
  type Sensibilidade,
} from "../telas/segredos/apiAgrupamentos";

/** Tipos do primeiro nível do menu "{{". */
export type TipoReferencia = "secret" | "basic" | "bearer" | "value" | "group";
/** Tipos que apontam para um nome (segredo ou Value) no segundo nível. */
export type TipoComNome = Exclude<TipoReferencia, "group">;

/** Nome do ícone Lucide de cada opção (o desenho fica em iconesPlaceholder). */
export type IconePlaceholder =
  | "key-round"
  | "user-round-key"
  | "shield-check"
  | "variable"
  | "layers"
  | "lock"
  | "id-card"
  | "eye"
  | "funnel";

export const TIPOS_REFERENCIA: ReadonlyArray<{
  tipo: TipoReferencia;
  rotulo: string;
  descricao: string;
  icone: IconePlaceholder;
}> = [
  {
    tipo: "secret",
    rotulo: "Segredo",
    descricao: "Valor puro de um segredo: {{secret:Nome}}",
    icone: "key-round",
  },
  {
    tipo: "basic",
    rotulo: "Basic auth",
    descricao:
      "Cabeçalho Basic (usuário e senha em base64): {{basic:Nome}}. Só segredos com usuário",
    icone: "user-round-key",
  },
  {
    tipo: "bearer",
    rotulo: "Bearer token",
    descricao: "Cabeçalho Bearer com o token: {{bearer:Nome}}",
    icone: "shield-check",
  },
  {
    tipo: "value",
    rotulo: "Value",
    descricao: "Variável comum (não secreta): {{value:Nome}}",
    icone: "variable",
  },
  {
    tipo: "group",
    rotulo: "Grupo",
    descricao: "Campo de um grupo de variáveis: {{group:Grupo:campo}}",
    icone: "layers",
  },
];

/** Filtros aceitos depois de "|", com a descrição exibida no autocompletar. */
export const FILTROS_PLACEHOLDER: ReadonlyArray<{
  nome: string;
  descricao: string;
}> = [
  {
    nome: "sem_pontuacao",
    descricao:
      "Remove pontos, traços, barras e espaços — ideal para CPF/CNPJ/telefone",
  },
  { nome: "maiusculo", descricao: "Converte o texto para MAIÚSCULO" },
  {
    nome: "lista",
    descricao: "Formata múltiplos itens em linha separados por vírgula",
  },
  {
    nome: "lista_itens",
    descricao: "Formata múltiplos itens como lista Markdown com marcadores",
  },
];

const ROTULO_SENSIBILIDADE: Record<Sensibilidade, string> = {
  token: "token",
  dado_pessoal: "dado pessoal",
  visivel: "visível",
};

const ICONE_SENSIBILIDADE: Record<Sensibilidade, IconePlaceholder> = {
  token: "lock",
  dado_pessoal: "id-card",
  visivel: "eye",
};

/** Só o que o menu usa de um segredo: nunca o valor. */
export type SegredoParaMenu = Pick<
  SegredoResumo,
  "nome" | "tipo" | "tem_usuario" | "descricao"
>;
/** Só o que o menu usa de um Value: nunca o valor. */
export type ValorParaMenu = Pick<ValorResumo, "nome" | "tipo" | "descricao">;

/** Tudo o que o menu e o destaque precisam, lido de uma vez. */
export interface DadosPlaceholders {
  segredos: SegredoParaMenu[];
  valores: ValorParaMenu[];
  agrupamentos: AgrupamentoResumo[];
}

/** Acesso aos dados, injetável para permitir testes com um falso. */
export interface ApiPlaceholders {
  listarSegredos(): Promise<SegredoParaMenu[]>;
  listarValores(): Promise<ValorParaMenu[]>;
  listarAgrupamentos(): Promise<AgrupamentoResumo[]>;
}

/** Implementação real, ligada aos comandos do aplicativo. */
export const apiPlaceholdersReal: ApiPlaceholders = {
  listarSegredos,
  listarValores,
  listarAgrupamentos,
};

/**
 * O que o cursor está digitando dentro de um "{{" ainda não fechado.
 * `inicioSubstituicao` é o índice, no texto antes do cursor, onde começa a consulta a substituir.
 */
export type ContextoPlaceholder =
  | { modo: "tipo"; consulta: string; inicioSubstituicao: number }
  | {
      modo: "nome";
      tipo: TipoComNome;
      consulta: string;
      inicioSubstituicao: number;
    }
  | { modo: "grupo"; consulta: string; inicioSubstituicao: number }
  | {
      modo: "campo";
      grupo: string;
      consulta: string;
      inicioSubstituicao: number;
      legado: boolean;
    }
  | {
      modo: "filtro";
      grupo: string;
      campo: string;
      consulta: string;
      inicioSubstituicao: number;
    };

export type ModoPlaceholder = ContextoPlaceholder["modo"];

const TIPOS_COM_NOME: ReadonlySet<string> = new Set([
  "secret",
  "basic",
  "bearer",
  "value",
]);
const IDENTIFICADOR_PARCIAL = /^[A-Za-z0-9_]*$/;

/** Separa "group:G:c" (ou "G.c", na forma antiga) em grupo e campo; null se não for referência de grupo. */
function grupoECampo(parte: string): { grupo: string; campo: string } | null {
  const comTipo = /^\s*group\s*:\s*([^:]*?)\s*:\s*([^:]*?)\s*$/i.exec(parte);
  if (comTipo) return { grupo: comTipo[1], campo: comTipo[2] };
  if (parte.includes(":")) return null;
  const limpo = parte.trim();
  const p = limpo.indexOf(".");
  if (p < 0) return { grupo: limpo, campo: "" };
  return { grupo: limpo.slice(0, p), campo: limpo.slice(p + 1).trim() };
}

/** Descobre se o cursor está dentro de um "{{" não fechado e em que nível do menu está. */
export function contextoDoPlaceholder(
  textoAntesDoCursor: string,
): ContextoPlaceholder | null {
  const achado = /\{\{([^{}\n]*)$/.exec(textoAntesDoCursor);
  if (!achado) return null;
  const miolo = achado[1];
  const fim = textoAntesDoCursor.length;
  const comConsulta = (consulta: string) => ({
    consulta,
    inicioSubstituicao: fim - consulta.length,
  });

  // Filtro: depois do último "|".
  const barra = miolo.indexOf("|");
  if (barra >= 0) {
    const ref = grupoECampo(miolo.slice(0, barra));
    if (!ref || ref.grupo === "") return null;
    const consulta = miolo.slice(miolo.lastIndexOf("|") + 1).trimStart();
    if (!IDENTIFICADOR_PARCIAL.test(consulta)) return null;
    return {
      modo: "filtro",
      grupo: ref.grupo,
      campo: ref.campo,
      ...comConsulta(consulta),
    };
  }

  const texto = miolo.trimStart();
  const comTipo = /^([A-Za-z]+)\s*:\s*/.exec(texto);
  if (comTipo) {
    const tipo = comTipo[1].toLowerCase();
    const resto = texto.slice(comTipo[0].length);
    if (TIPOS_COM_NOME.has(tipo)) {
      if (!IDENTIFICADOR_PARCIAL.test(resto)) return null;
      return { modo: "nome", tipo: tipo as TipoComNome, ...comConsulta(resto) };
    }
    if (tipo !== "group") return null;
    const doisPontos = resto.indexOf(":");
    if (doisPontos < 0) {
      if (!IDENTIFICADOR_PARCIAL.test(resto)) return null;
      return { modo: "grupo", ...comConsulta(resto) };
    }
    const grupo = resto.slice(0, doisPontos).trim();
    const consulta = resto.slice(doisPontos + 1).trimStart();
    if (grupo === "" || !IDENTIFICADOR_PARCIAL.test(consulta)) return null;
    return { modo: "campo", grupo, legado: false, ...comConsulta(consulta) };
  }
  if (texto.includes(":")) return null;

  // Forma antiga {{Grupo.campo}}: continua com sugestão de campo.
  const ponto = texto.indexOf(".");
  if (ponto >= 0) {
    const grupo = texto.slice(0, ponto);
    const consulta = texto.slice(ponto + 1);
    if (
      grupo === "" ||
      !IDENTIFICADOR_PARCIAL.test(grupo) ||
      !IDENTIFICADOR_PARCIAL.test(consulta)
    )
      return null;
    return { modo: "campo", grupo, legado: true, ...comConsulta(consulta) };
  }
  if (!IDENTIFICADOR_PARCIAL.test(texto)) return null;
  return { modo: "tipo", ...comConsulta(texto) };
}

/** Opção do menu já calculada, sem nenhum valor. */
export interface OpcaoPlaceholder {
  /** Texto exibido e inserido. */
  rotulo: string;
  /** Rótulo amigável exibido no lugar do texto inserido (só no nível dos tipos). */
  titulo?: string;
  /** Linha curta ao lado do rótulo. */
  detalhe: string;
  /** Texto longo do painel de informação. */
  info: string;
  icone: IconePlaceholder;
}

function normalizar(texto: string): string {
  return texto.trim().toLowerCase();
}

/** Mantém o que contém a consulta, com quem começa por ela primeiro. */
function filtrarOrdenar<T>(
  itens: readonly T[],
  consulta: string,
  chave: (item: T) => string[],
  soPrefixo = false,
): T[] {
  const q = normalizar(consulta);
  const pontuados: Array<{ item: T; nota: number; indice: number }> = [];
  itens.forEach((item, indice) => {
    const textos = chave(item).map(normalizar);
    if (q === "") return void pontuados.push({ item, nota: 0, indice });
    if (textos.some((t) => t.startsWith(q)))
      return void pontuados.push({ item, nota: 0, indice });
    if (!soPrefixo && textos.some((t) => t.includes(q)))
      pontuados.push({ item, nota: 1, indice });
  });
  return pontuados
    .sort((a, b) => a.nota - b.nota || a.indice - b.indice)
    .map((p) => p.item);
}

function acharGrupo(
  agrupamentos: readonly AgrupamentoResumo[],
  nome: string,
): AgrupamentoResumo | undefined {
  const alvo = normalizar(nome);
  return agrupamentos.find((a) => a.nome.toLowerCase() === alvo);
}

function opcaoDeCampo(c: CampoResumo): OpcaoPlaceholder {
  const partes = [c.rotulo, ROTULO_SENSIBILIDADE[c.sensibilidade]];
  if (!c.preenchido) partes.push("vazio");
  return {
    rotulo: c.chave,
    detalhe: partes.join(" · "),
    info: c.descricao,
    icone: ICONE_SENSIBILIDADE[c.sensibilidade],
  };
}

/** Sugestões para o contexto. Função pura; nunca expõe valores. */
export function sugerirOpcoesPlaceholder(
  ctx: ContextoPlaceholder,
  dados: DadosPlaceholders,
): OpcaoPlaceholder[] {
  switch (ctx.modo) {
    case "tipo":
      return filtrarOrdenar(
        TIPOS_REFERENCIA,
        ctx.consulta,
        (t) => [t.tipo, t.rotulo],
        true,
      ).map((t) => ({
        rotulo: t.tipo,
        titulo: t.rotulo,
        detalhe: t.tipo,
        info: t.descricao,
        icone: t.icone,
      }));
    case "nome": {
      const icone =
        TIPOS_REFERENCIA.find((t) => t.tipo === ctx.tipo)?.icone ?? "key-round";
      if (ctx.tipo === "value") {
        return filtrarOrdenar(dados.valores, ctx.consulta, (v) => [v.nome]).map(
          (v) => ({
            rotulo: v.nome,
            detalhe: v.tipo,
            info: v.descricao,
            icone,
          }),
        );
      }
      const candidatos =
        ctx.tipo === "basic"
          ? dados.segredos.filter((s) => s.tem_usuario)
          : dados.segredos;
      return filtrarOrdenar(candidatos, ctx.consulta, (s) => [s.nome]).map(
        (s) => ({
          rotulo: s.nome,
          detalhe: s.tipo,
          info: s.descricao,
          icone,
        }),
      );
    }
    case "grupo":
      return filtrarOrdenar(dados.agrupamentos, ctx.consulta, (a) => [
        a.nome,
      ]).map((a) => ({
        rotulo: a.nome,
        detalhe: `${a.campos.length} ${a.campos.length === 1 ? "campo" : "campos"}`,
        info: a.descricao,
        icone: "layers",
      }));
    case "campo": {
      const grupo = acharGrupo(dados.agrupamentos, ctx.grupo);
      if (!grupo) return [];
      return filtrarOrdenar(grupo.campos, ctx.consulta, (c) => [
        c.chave,
        c.rotulo,
      ]).map(opcaoDeCampo);
    }
    case "filtro":
      return filtrarOrdenar(FILTROS_PLACEHOLDER, ctx.consulta, (f) => [
        f.nome,
      ]).map((f) => ({
        rotulo: f.nome,
        detalhe: "filtro",
        info: f.descricao,
        icone: "funnel",
      }));
  }
}

/** Mensagem do menu quando não há o que sugerir (o menu não fica mudo nem some sem explicação). */
export function mensagemSemOpcoes(
  ctx: ContextoPlaceholder,
  dados: DadosPlaceholders | null,
): string | null {
  if (dados === null)
    return ctx.modo === "tipo" ? null : "Destrave os segredos para ver a lista";
  if (ctx.consulta.trim() !== "") return null;
  switch (ctx.modo) {
    case "nome":
      if (ctx.tipo === "value") return "Nenhum Value cadastrado";
      if (ctx.tipo === "basic") return "Nenhum segredo com usuário cadastrado";
      return "Nenhum segredo cadastrado";
    case "grupo":
      return "Nenhum grupo cadastrado";
    case "campo":
      return acharGrupo(dados.agrupamentos, ctx.grupo)
        ? "Este grupo não tem campos"
        : `Grupo "${ctx.grupo}" não encontrado`;
    default:
      return null;
  }
}

/**
 * Texto a inserir no lugar da consulta, quanto o cursor avança e se o menu reabre logo depois.
 * Tipo e grupo terminam com ":" para seguir ao próximo nível. Nome, campo e filtro fecham com "}}";
 * se as chaves já existem logo depois do cursor, não são duplicadas e o cursor pula por cima.
 */
export function textoDeAplicacaoPlaceholder(
  modo: ModoPlaceholder,
  valor: string,
  textoDepoisDoCursor: string,
): { inserir: string; deslocamento: number; reabrir: boolean } {
  if (modo === "tipo" || modo === "grupo") {
    const inserir = `${valor}:`;
    return { inserir, deslocamento: inserir.length, reabrir: true };
  }
  if (textoDepoisDoCursor.startsWith("}}")) {
    return { inserir: valor, deslocamento: valor.length + 2, reabrir: false };
  }
  const inserir = `${valor}}}`;
  return { inserir, deslocamento: inserir.length, reabrir: false };
}

/** Estado visual de uma referência no texto. */
export type EstadoPlaceholder = "valido" | "invalido" | "neutro";

export interface PlaceholderClassificado {
  inicio: number;
  fim: number;
  estado: EstadoPlaceholder;
  motivo: string;
}

const REGEX_COM_NOME =
  /\{\{\s*(secret|basic|bearer|value)\s*:\s*([A-Za-z_][A-Za-z0-9_]*)(?:\.([A-Za-z_]+))?\s*\}\}/gi;
const REGEX_GROUP = /\{\{\s*group\s*:([^{}\n]*)\}\}/gi;
// Mesma forma aceita pelo backend (crates/vault/src/sintaxe.rs).
const REGEX_LEGADO =
  /\{\{\s*([A-Za-z_][A-Za-z0-9_]{0,63})\.([A-Za-z_][A-Za-z0-9_]{0,63})((?:\s*\|\s*[A-Za-z_][A-Za-z0-9_]*)*)\s*\}\}/g;

function classificarComNome(
  tipo: TipoComNome,
  nome: string,
  dados: DadosPlaceholders,
) {
  const segredo = dados.segredos.find((s) => s.nome === nome);
  const valor = dados.valores.find((v) => v.nome === nome);
  if (tipo === "value") {
    if (valor)
      return { estado: "valido" as const, motivo: `Value ${valor.nome}` };
    if (segredo)
      return {
        estado: "invalido" as const,
        motivo: `${nome} é um segredo: use {{secret:${nome}}}`,
      };
    return {
      estado: "invalido" as const,
      motivo: `Value "${nome}" não encontrado`,
    };
  }
  if (!segredo) {
    if (valor && tipo === "secret")
      return { estado: "valido" as const, motivo: `Value ${valor.nome}` };
    if (valor)
      return {
        estado: "invalido" as const,
        motivo: `${nome} é um Value: use {{value:${nome}}}`,
      };
    return {
      estado: "invalido" as const,
      motivo: `Segredo "${nome}" não encontrado`,
    };
  }
  if (tipo === "basic" && !segredo.tem_usuario) {
    return {
      estado: "invalido" as const,
      motivo: `${nome} não tem usuário, então {{basic:${nome}}} não pode ser montado`,
    };
  }
  return {
    estado: "valido" as const,
    motivo: `Segredo ${segredo.nome} (${segredo.tipo})`,
  };
}

function classificarGrupo(
  grupoNome: string,
  chave: string,
  filtros: string[],
  dados: DadosPlaceholders,
) {
  if (grupoNome === "" || chave === "") {
    return {
      estado: "invalido" as const,
      motivo: "Referência de grupo incompleta: use {{group:Grupo:campo}}",
    };
  }
  const grupo = acharGrupo(dados.agrupamentos, grupoNome);
  if (!grupo)
    return {
      estado: "invalido" as const,
      motivo: `Agrupamento "${grupoNome}" não encontrado`,
    };
  const campo = grupo.campos.find(
    (c) => c.chave.toLowerCase() === chave.toLowerCase(),
  );
  if (!campo)
    return {
      estado: "invalido" as const,
      motivo: `Campo "${chave}" não existe em "${grupo.nome}"`,
    };
  for (const filtro of filtros) {
    if (!FILTROS_PLACEHOLDER.some((f) => f.nome === filtro)) {
      return {
        estado: "invalido" as const,
        motivo: `Filtro desconhecido: "${filtro}"`,
      };
    }
  }
  if (!campo.preenchido) {
    return {
      estado: "invalido" as const,
      motivo: `Campo "${campo.chave}" está vazio em "${grupo.nome}"`,
    };
  }
  return {
    estado: "valido" as const,
    motivo: `${campo.rotulo} (${ROTULO_SENSIBILIDADE[campo.sensibilidade]})`,
  };
}

function separarFiltros(texto: string): string[] {
  return texto
    .split("|")
    .map((f) => f.trim())
    .filter((f) => f !== "");
}

/**
 * Encontra as referências do Environment Keys no texto e as classifica. Com `dados` nulo
 * (cofre travado ou ainda não carregado), todas ficam neutras, sem acusar erro.
 */
export function encontrarEClassificarPlaceholders(
  texto: string,
  dados: DadosPlaceholders | null,
): PlaceholderClassificado[] {
  const resultado: PlaceholderClassificado[] = [];
  const neutro = {
    estado: "neutro" as const,
    motivo: "Destrave os segredos para validar esta referência",
  };

  for (const achado of texto.matchAll(
    new RegExp(REGEX_COM_NOME.source, "gi"),
  )) {
    const tipo = achado[1].toLowerCase() as TipoComNome;
    const { estado, motivo } =
      dados === null ? neutro : classificarComNome(tipo, achado[2], dados);
    resultado.push({
      inicio: achado.index,
      fim: achado.index + achado[0].length,
      estado,
      motivo,
    });
  }
  for (const achado of texto.matchAll(new RegExp(REGEX_GROUP.source, "gi"))) {
    const miolo = achado[1];
    const barra = miolo.indexOf("|");
    const partes = (barra >= 0 ? miolo.slice(0, barra) : miolo)
      .split(":")
      .map((p) => p.trim());
    const filtros = barra >= 0 ? separarFiltros(miolo.slice(barra + 1)) : [];
    const { estado, motivo } =
      partes.length > 2
        ? {
            estado: "invalido" as const,
            motivo:
              "Referência de grupo com níveis demais: use {{group:Grupo:campo}}",
          }
        : dados === null
          ? neutro
          : classificarGrupo(partes[0] ?? "", partes[1] ?? "", filtros, dados);
    resultado.push({
      inicio: achado.index,
      fim: achado.index + achado[0].length,
      estado,
      motivo,
    });
  }
  for (const achado of texto.matchAll(new RegExp(REGEX_LEGADO.source, "g"))) {
    if (achado[0].includes(":")) continue;
    const { estado, motivo } =
      dados === null
        ? neutro
        : classificarGrupo(
            achado[1],
            achado[2],
            separarFiltros(achado[3]),
            dados,
          );
    resultado.push({
      inicio: achado.index,
      fim: achado.index + achado[0].length,
      estado,
      motivo,
    });
  }
  return resultado.sort((a, b) => a.inicio - b.inicio);
}

/** Lê os três conjuntos juntos; qualquer falha (cofre travado) vira null. */
export async function lerDadosPlaceholders(
  api: ApiPlaceholders,
): Promise<DadosPlaceholders | null> {
  try {
    const [segredos, valores, agrupamentos] = await Promise.all([
      api.listarSegredos(),
      api.listarValores(),
      api.listarAgrupamentos(),
    ]);
    return { segredos, valores, agrupamentos };
  } catch {
    return null;
  }
}

/** Leitura dos dados com validade curta, compartilhável entre o menu e o destaque. */
export function criarLeitorPlaceholders(api: ApiPlaceholders, ttlMs: number) {
  let valor: DadosPlaceholders | null = null;
  let carregadoEm = Number.NEGATIVE_INFINITY;
  let emCurso: Promise<DadosPlaceholders | null> | null = null;
  return {
    /** Último resultado conhecido, sem consultar. */
    atual: () => valor,
    /** True se o resultado já passou da validade. */
    vencido: () => Date.now() - carregadoEm >= ttlMs,
    async obter(): Promise<DadosPlaceholders | null> {
      if (Date.now() - carregadoEm < ttlMs) return valor;
      if (emCurso) return emCurso;
      emCurso = (async () => {
        const lido = await lerDadosPlaceholders(api);
        valor = lido;
        carregadoEm = Date.now();
        emCurso = null;
        return lido;
      })();
      return emCurso;
    },
  };
}
