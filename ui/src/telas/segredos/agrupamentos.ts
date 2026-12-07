// Lógica pura da tela de Agrupamentos (sem DOM, window ou @tauri-apps/api).
import type {
  AgrupamentoResumo,
  AlteracaoAgrupamento,
  DefinicaoTipo,
  NovoAgrupamento,
  Sensibilidade,
  TipoValor,
} from "./apiAgrupamentos";

export const MODELO_JSON_CREDENCIAL_API = JSON.stringify(
  {
    headers: {
      Authorization: "Bearer seu-token-aqui",
    },
    query: {},
    body: {},
  },
  null,
  2,
);

export interface RascunhoCampo {
  chave: string;
  rotulo: string;
  tipo_valor: TipoValor;
  sensibilidade: Sensibilidade;
  valor: string;
  descricao: string;
  obrigatorio?: boolean;
  preenchidoNoCofre?: boolean;
  editado?: boolean;
}

export interface RascunhoAgrupamento {
  nome: string;
  tipo_id: string;
  descricao: string;
  campos: RascunhoCampo[];
}

const REGEX_IDENTIFICADOR = /^[A-Za-z_][A-Za-z0-9_]{0,63}$/;

function normalizar(texto: string): string {
  return texto
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
}

function ehObjetoPlano(valor: unknown): valor is Record<string, unknown> {
  return typeof valor === "object" && valor !== null && !Array.isArray(valor);
}

function campoPreservadoNaEdicao(campo: RascunhoCampo, modoEdicao: boolean): boolean {
  if (!modoEdicao) return false;
  const ehSensivel = campo.sensibilidade === "token" || campo.sensibilidade === "dado_pessoal";
  if (!ehSensivel || !campo.preenchidoNoCofre) return false;
  if (campo.editado === false) return true;
  return campo.editado === undefined && campo.valor === "";
}

/** Valida identificador no padrão do cofre: letras, números e `_`, iniciando por letra ou `_`, até 64 chars. */
export function validarNomeIdentificador(nome: string): string | null {
  if (!REGEX_IDENTIFICADOR.test(nome)) {
    return "O identificador deve começar com letra ou sublinhado e conter até 64 caracteres (letras, números e _).";
  }
  return null;
}

/** Valida JSON de credencial de API (objeto JSON válido, com `headers`/`query` como objetos quando presentes). */
export function validarJsonCredencial(texto: string): string | null {
  if (texto.trim() === "") {
    return "O JSON de credencial não pode ficar vazio.";
  }
  let analisado: unknown;
  try {
    analisado = JSON.parse(texto);
  } catch (erro) {
    const detalhe = erro instanceof Error ? erro.message : "sintaxe inválida";
    return `JSON inválido: ${detalhe}`;
  }
  if (!ehObjetoPlano(analisado)) {
    return "O JSON de credencial deve ser um objeto JSON.";
  }
  for (const secao of ["headers", "query"] as const) {
    if (secao in analisado && analisado[secao] !== undefined && !ehObjetoPlano(analisado[secao])) {
      return `A propriedade "${secao}" deve ser um objeto JSON.`;
    }
  }
  return null;
}

/** Gera a lista inicial de campos de rascunho a partir da definição do tipo selecionado. */
export function camposIniciaisDoTipo(tipo: DefinicaoTipo): RascunhoCampo[] {
  return tipo.campos.map((campo) => ({
    chave: campo.chave,
    rotulo: campo.rotulo,
    tipo_valor: campo.tipo_valor,
    sensibilidade: campo.sensibilidade_padrao,
    valor: "",
    descricao: campo.descricao,
    obrigatorio: campo.obrigatorio,
    preenchidoNoCofre: false,
    editado: false,
  }));
}

/** Filtra agrupamentos por texto de busca (sem acento/maiúsculas), tipo e sensibilidade de campo. */
export function filtrarAgrupamentos(
  lista: AgrupamentoResumo[],
  busca: string,
  tipoId = "",
  sensibilidade: "" | Sensibilidade = "",
): AgrupamentoResumo[] {
  const termo = normalizar(busca.trim());
  const tipoFiltro = tipoId.trim();

  return lista.filter((agrupamento) => {
    if (tipoFiltro && agrupamento.tipo_id !== tipoFiltro) {
      return false;
    }
    if (sensibilidade && !agrupamento.campos.some((c) => c.sensibilidade === sensibilidade)) {
      return false;
    }
    if (!termo) {
      return true;
    }
    const textos = [
      agrupamento.nome,
      agrupamento.descricao,
      agrupamento.tipo_id,
      ...agrupamento.campos.flatMap((c) => [
        c.chave,
        c.rotulo,
        c.sensibilidade === "visivel" ? (c.valor_visivel ?? "") : "",
      ]),
    ];
    return textos.some((parte) => normalizar(parte).includes(termo));
  });
}

/** Valida um rascunho de agrupamento antes de enviar criação ou edição ao backend. */
export function validarFormularioAgrupamento(
  rascunho: RascunhoAgrupamento,
  modoEdicao = false,
): string | null {
  const erroNome = validarNomeIdentificador(rascunho.nome.trim());
  if (erroNome) {
    return erroNome;
  }
  if (rascunho.tipo_id.trim() === "") {
    return "Selecione o tipo do agrupamento.";
  }

  const chavesVistas = new Set<string>();
  for (const campo of rascunho.campos) {
    const chave = campo.chave.trim();
    const erroChave = validarNomeIdentificador(chave);
    if (erroChave) {
      return `Chave de campo inválida "${campo.chave}": ${erroChave}`;
    }
    const normalizada = chave.toLowerCase();
    if (chavesVistas.has(normalizada)) {
      return `Campo repetido no agrupamento: ${chave}.`;
    }
    chavesVistas.add(normalizada);

    const preservado = campoPreservadoNaEdicao(campo, modoEdicao);
    if (campo.obrigatorio && !preservado && campo.valor.trim() === "") {
      return `O campo "${campo.rotulo.trim() || chave}" é obrigatório.`;
    }
    if (!preservado && campo.tipo_valor === "json" && campo.valor.trim() !== "") {
      const erroJson = validarJsonCredencial(campo.valor);
      if (erroJson) {
        return `Campo "${campo.rotulo.trim() || chave}": ${erroJson}`;
      }
    }
  }

  return null;
}

/** Monta o payload de criação (`NovoAgrupamento`) a partir do rascunho validado. */
export function montarPayloadCriacao(rascunho: RascunhoAgrupamento): NovoAgrupamento {
  return {
    nome: rascunho.nome.trim(),
    tipo_id: rascunho.tipo_id.trim(),
    descricao: rascunho.descricao.trim(),
    campos: rascunho.campos.map((campo) => ({
      chave: campo.chave.trim(),
      rotulo: campo.rotulo.trim() || campo.chave.trim(),
      tipo_valor: campo.tipo_valor,
      sensibilidade: campo.sensibilidade,
      valor: campo.valor,
      descricao: campo.descricao.trim(),
    })),
  };
}

/**
 * Monta o payload de edição (`AlteracaoAgrupamento`), enviando `valor: null` para campos
 * `token` ou `dado_pessoal` já preenchidos no cofre que não foram editados.
 */
export function montarPayloadEdicao(rascunho: RascunhoAgrupamento): AlteracaoAgrupamento {
  return {
    nome: rascunho.nome.trim(),
    tipo_id: rascunho.tipo_id.trim(),
    descricao: rascunho.descricao.trim(),
    campos: rascunho.campos.map((campo) => ({
      chave: campo.chave.trim(),
      rotulo: campo.rotulo.trim() || campo.chave.trim(),
      tipo_valor: campo.tipo_valor,
      sensibilidade: campo.sensibilidade,
      valor: campoPreservadoNaEdicao(campo, true) ? null : campo.valor,
      descricao: campo.descricao.trim(),
    })),
  };
}

/** Rótulo amigável em português para cada nível de sensibilidade. */
export function rotuloSensibilidade(s: Sensibilidade): string {
  switch (s) {
    case "token":
      return "Token / Segredo";
    case "dado_pessoal":
      return "Dado pessoal";
    case "visivel":
      return "Visível";
  }
}

/** Conta quantos agrupamentos usam cada `tipo_id` (normalizado em minúsculas). */
export function contarAgrupamentosPorTipo(lista: AgrupamentoResumo[]): Map<string, number> {
  const contagem = new Map<string, number>();
  for (const ag of lista) {
    const chave = ag.tipo_id.toLowerCase();
    contagem.set(chave, (contagem.get(chave) ?? 0) + 1);
  }
  return contagem;
}

/** Motivo acessível para bloquear a exclusão de um tipo de agrupamento, ou `null` se puder excluir. */
export function motivoBloqueioExclusaoTipo(tipo: DefinicaoTipo, emUso: number): string | null {
  if (tipo.predefinido) {
    return "Tipos predefinidos são protegidos e não podem ser excluídos.";
  }
  if (emUso > 0) {
    const unidade = emUso === 1 ? "agrupamento" : "agrupamentos";
    const referencia = emUso === 1 ? "esse agrupamento" : "esses agrupamentos";
    return `Em uso por ${emUso} ${unidade}. Mude o tipo ou remova ${referencia} antes de excluir este tipo.`;
  }
  return null;
}
