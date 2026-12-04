import {
  caminhoDaAba,
  caminhoDeNotaValido,
  ehIdAba,
  ehIdModulo,
  ehIdQuadro,
  idDaNota,
  idDoArquivo,
  idDoQuadro,
  usaPainelDoModulo,
  type IdAba,
} from "./modulos";

/** Cabe a faixa de visões do painel esquerdo (5 botões de 34px e gaps) numa linha. */
export const LARGURA_MINIMA = 224;
export const LARGURA_MAXIMA = 480;
export const CHAVE_ARMAZENAMENTO = "aie2.casca";
/** Máximo de notas guardadas nos recentes. */
export const LIMITE_RECENTES = 12;
/** Máximo de abas aceitas ao carregar o estado salvo. */
export const LIMITE_ABAS = 40;

/** Modos de tela cheia do editor: nenhum, foco (Fullscreen API) ou trabalho (sem laterais). */
export type TelaCheia = "nenhum" | "foco" | "trabalho";

/** Visões do painel esquerdo: árvore de arquivos, busca, favoritos e tags. */
export type VisaoPainel = "arquivos" | "busca" | "favoritos" | "tags";

const VISOES_PAINEL: readonly VisaoPainel[] = ["arquivos", "busca", "favoritos", "tags"];

/** Indica se o valor é uma visão conhecida do painel esquerdo. */
function ehVisaoPainel(valor: unknown): valor is VisaoPainel {
  return typeof valor === "string" && (VISOES_PAINEL as readonly string[]).includes(valor);
}

/** Estado da casca: abas abertas, aba ativa, notas recentes, painéis e tela cheia. */
export interface EstadoCasca {
  abas: IdAba[];
  ativa: IdAba | null;
  /** Caminhos das notas abertas por último, a mais recente primeiro. */
  recentes: string[];
  esquerdaAberta: boolean;
  direitaAberta: boolean;
  larguraEsquerda: number;
  larguraDireita: number;
  /** Modo de tela cheia vigente (transitório; não persiste entre sessões). */
  telaCheia: TelaCheia;
  /** Visão escolhida no painel esquerdo. */
  visaoEsquerda: VisaoPainel;
}

export const ESTADO_INICIAL: EstadoCasca = {
  abas: ["status"],
  ativa: "status",
  recentes: [],
  esquerdaAberta: true,
  direitaAberta: true,
  larguraEsquerda: 250,
  larguraDireita: 320,
  telaCheia: "nenhum",
  visaoEsquerda: "arquivos",
};

/** Cópia independente do estado inicial. */
function copiaInicial(): EstadoCasca {
  return { ...ESTADO_INICIAL, abas: [...ESTADO_INICIAL.abas], recentes: [...ESTADO_INICIAL.recentes] };
}

/** Cópia rasa do estado com os arrays copiados. */
function copia(estado: EstadoCasca): EstadoCasca {
  return { ...estado, abas: [...estado.abas], recentes: [...estado.recentes] };
}

/** Limita a largura ao intervalo permitido, arredondando. */
function limitarLargura(largura: number): number {
  return Math.min(LARGURA_MAXIMA, Math.max(LARGURA_MINIMA, Math.round(largura)));
}

/** Abre uma aba (ou só a ativa, se já existir). */
export function abrir(estado: EstadoCasca, id: IdAba): EstadoCasca {
  const base = copia(estado);
  if (base.abas.includes(id)) return { ...base, ativa: id };
  return { ...base, abas: [...base.abas, id], ativa: id };
}

/**
 * Abre a aba em segundo plano (AIE-57): acrescenta no fim da barra sem trocar a
 * aba ativa; se já estiver aberta, não muda nada.
 */
export function abrirEmSegundoPlano(estado: EstadoCasca, id: IdAba): EstadoCasca {
  if (estado.abas.includes(id)) return estado;
  const base = copia(estado);
  return { ...base, abas: [...base.abas, id] };
}

/**
 * Abre uma nota/arquivo respeitando a regra de substituição da aba ativa:
 * - se a aba já estiver aberta, só a ativa;
 * - se `novaAba` ou `protegida` for verdadeiro, ou se não houver aba de nota/arquivo ativa
 *   (ex.: módulo ativo ou nenhuma aba), abre em uma nova aba;
 * - caso contrário, substitui a aba ativa de nota/arquivo no mesmo lugar.
 */
export function abrirOuSubstituir(
  estado: EstadoCasca,
  id: IdAba,
  opcoes?: { novaAba?: boolean; protegida?: boolean },
): EstadoCasca {
  const base = copia(estado);
  if (base.abas.includes(id)) return { ...base, ativa: id };
  const ativaEhArquivo = base.ativa !== null && caminhoDaAba(base.ativa) !== null;
  if (opcoes?.novaAba || opcoes?.protegida || !ativaEhArquivo) {
    return { ...base, abas: [...base.abas, id], ativa: id };
  }
  const abas = base.abas.map((aba) => (aba === base.ativa ? id : aba));
  return { ...base, abas, ativa: id };
}

/**
 * Volta o painel esquerdo para a árvore de arquivos ("Notas") e ativa na área
 * central a última aba de nota/arquivo aberta (ou null para mostrar a tela vazia
 * de notas quando nenhuma nota ou arquivo estiver aberto).
 */
export function ativarNotas(estado: EstadoCasca, historico: readonly string[] = []): EstadoCasca {
  const base = { ...copia(estado), esquerdaAberta: true, visaoEsquerda: "arquivos" as VisaoPainel };
  if (base.ativa !== null && caminhoDaAba(base.ativa) !== null) return base;
  for (let i = historico.length - 1; i >= 0; i--) {
    const id = historico[i] as IdAba;
    if (base.abas.includes(id) && caminhoDaAba(id) !== null) {
      return { ...base, ativa: id };
    }
  }
  for (const caminho of base.recentes) {
    const id = idDaNota(caminho);
    if (base.abas.includes(id)) return { ...base, ativa: id };
  }
  for (let i = base.abas.length - 1; i >= 0; i--) {
    const id = base.abas[i];
    if (caminhoDaAba(id) !== null) return { ...base, ativa: id };
  }
  return { ...base, ativa: null };
}

/** Fecha uma aba; se era a ativa, ativa a da direita, senão a anterior. */
export function fechar(estado: EstadoCasca, id: IdAba): EstadoCasca {
  const indice = estado.abas.indexOf(id);
  if (indice === -1) return copia(estado);
  const abas = estado.abas.filter((a) => a !== id);
  const base = { ...copia(estado), abas };
  if (estado.ativa !== id) return base;
  const ativa = abas[indice] ?? abas[indice - 1] ?? null;
  return { ...base, ativa };
}

/** Ativa uma aba, apenas se estiver aberta. */
export function ativar(estado: EstadoCasca, id: IdAba): EstadoCasca {
  if (!estado.abas.includes(id)) return copia(estado);
  return { ...copia(estado), ativa: id };
}

/**
 * Move uma aba para outro índice (limitado a [0, abas.length - 1]); a aba ativa
 * não muda. Aba inexistente devolve uma cópia.
 */
export function moverAba(estado: EstadoCasca, id: IdAba, indice: number): EstadoCasca {
  const origem = estado.abas.indexOf(id);
  if (origem === -1) return copia(estado);
  const destino = Math.min(estado.abas.length - 1, Math.max(0, Math.trunc(indice)));
  const abas = estado.abas.filter((a) => a !== id);
  abas.splice(destino, 0, id);
  return { ...copia(estado), abas };
}

/** Ids das abas que "Fechar outras" fecha: todas menos a informada. */
export function abasParaFecharOutras(estado: EstadoCasca, id: IdAba): IdAba[] {
  return estado.abas.filter((a) => a !== id);
}

/** Ids das abas que ficam à direita da informada (vazio se ela não existe). */
export function abasParaFecharADireita(estado: EstadoCasca, id: IdAba): IdAba[] {
  const indice = estado.abas.indexOf(id);
  if (indice === -1) return [];
  return estado.abas.slice(indice + 1);
}

/** Gira a aba ativa em ciclo, com o deslocamento dado. */
function girar(estado: EstadoCasca, passo: 1 | -1): EstadoCasca {
  const total = estado.abas.length;
  if (total <= 1) return copia(estado);
  const atual = estado.ativa === null ? -1 : estado.abas.indexOf(estado.ativa);
  const destino = atual === -1 ? 0 : (atual + passo + total) % total;
  return { ...copia(estado), ativa: estado.abas[destino] };
}

export function proxima(estado: EstadoCasca): EstadoCasca {
  return girar(estado, 1);
}

export function anterior(estado: EstadoCasca): EstadoCasca {
  return girar(estado, -1);
}

export function alternarEsquerda(estado: EstadoCasca): EstadoCasca {
  return { ...copia(estado), esquerdaAberta: !estado.esquerdaAberta };
}

export function alternarDireita(estado: EstadoCasca): EstadoCasca {
  return { ...copia(estado), direitaAberta: !estado.direitaAberta };
}

/** Alterna o modo foco (tela cheia da área central via Fullscreen API). */
export function alternarFoco(estado: EstadoCasca): EstadoCasca {
  return { ...copia(estado), telaCheia: estado.telaCheia === "foco" ? "nenhum" : "foco" };
}

/** Alterna o modo trabalho (esconde os painéis laterais, sem Fullscreen API). */
export function alternarTrabalho(estado: EstadoCasca): EstadoCasca {
  return { ...copia(estado), telaCheia: estado.telaCheia === "trabalho" ? "nenhum" : "trabalho" };
}

/** Painel esquerdo visível? O modo trabalho esconde os dois painéis. */
export function painelEsquerdoVisivel(estado: EstadoCasca): boolean {
  return estado.esquerdaAberta && estado.telaCheia !== "trabalho";
}

/** Painel direito visível? O modo trabalho esconde os dois painéis. */
export function painelDireitoVisivel(estado: EstadoCasca): boolean {
  return estado.direitaAberta && estado.telaCheia !== "trabalho";
}

/** Define a largura de um painel, limitada a [LARGURA_MINIMA, LARGURA_MAXIMA]. */
export function redimensionar(
  estado: EstadoCasca,
  lado: "esquerda" | "direita",
  largura: number,
): EstadoCasca {
  const valor = limitarLargura(largura);
  const base = copia(estado);
  return lado === "esquerda" ? { ...base, larguraEsquerda: valor } : { ...base, larguraDireita: valor };
}

/** Põe a nota no topo dos recentes, sem repetir, até LIMITE_RECENTES. */
export function registrarRecente(estado: EstadoCasca, caminho: string): EstadoCasca {
  const recentes = [caminho, ...estado.recentes.filter((c) => c !== caminho)].slice(0, LIMITE_RECENTES);
  return { ...copia(estado), recentes };
}

/** Tira a nota dos recentes. */
export function removerRecente(estado: EstadoCasca, caminho: string): EstadoCasca {
  return { ...copia(estado), recentes: estado.recentes.filter((c) => c !== caminho) };
}

/**
 * Mostra uma visão do painel esquerdo (árvore, busca, favoritos ou tags) para a IA apontar algo
 * (AIE-72): abre o painel, sai dos modos foco e trabalho e, se a aba ativa é um módulo que troca o
 * painel pelas suas próprias seções (Configurações, Sessões...), volta para a aba de notas.
 */
export function mostrarVisaoNoPainel(
  estado: EstadoCasca,
  visao: VisaoPainel,
  historico: readonly string[] = [],
): EstadoCasca {
  const ativa = estado.ativa;
  const base = ativa !== null && ehIdModulo(ativa) && usaPainelDoModulo(ativa) ? ativarNotas(estado, historico) : copia(estado);
  return { ...base, esquerdaAberta: true, visaoEsquerda: visao, telaCheia: "nenhum" };
}

/** Escolhe a visão do painel esquerdo. */
export function mudarVisaoEsquerda(estado: EstadoCasca, visao: VisaoPainel): EstadoCasca {
  return { ...copia(estado), visaoEsquerda: visao };
}

/**
 * Indica se o caminho é o próprio `alvo` (arquivo) ou está dentro dele (pasta).
 */
function afetado(caminho: string, alvo: string, ehPasta: boolean): boolean {
  if (ehPasta) return caminho === alvo || caminho.startsWith(`${alvo}/`);
  return caminho === alvo;
}

/** Troca o prefixo `de` por `para` no caminho, se ele for afetado; senão devolve null. */
function trocarPrefixo(caminho: string, de: string, para: string, ehPasta: boolean): string | null {
  if (!afetado(caminho, de, ehPasta)) return null;
  return para + caminho.slice(de.length);
}

/** Id da aba de um caminho: nota se termina em ".md", senão arquivo. */
function idDoCaminho(caminho: string): IdAba {
  return caminho.toLowerCase().endsWith(".md") ? idDaNota(caminho) : idDoArquivo(caminho);
}

/**
 * Acompanha uma renomeação ou mudança de lugar: as abas de nota e de arquivo
 * do caminho `de` (ou de dentro da pasta `de`) passam para `para`, com o id
 * refeito pela extensão nova; a ativa acompanha e os recentes trocam o prefixo,
 * sem repetir.
 */
export function renomearCaminho(
  estado: EstadoCasca,
  de: string,
  para: string,
  ehPasta: boolean,
): EstadoCasca {
  const novoId = (id: IdAba): IdAba => {
    const caminho = caminhoDaAba(id);
    if (caminho === null) return id;
    const novo = trocarPrefixo(caminho, de, para, ehPasta);
    if (novo === null) return id;
    if (ehIdQuadro(id) && novo.toLowerCase().endsWith(".md")) return idDoQuadro(novo);
    return idDoCaminho(novo);
  };
  const abas: IdAba[] = [];
  for (const id of estado.abas) {
    const novo = novoId(id);
    if (!abas.includes(novo)) abas.push(novo);
  }
  const ativa = estado.ativa === null ? null : novoId(estado.ativa);
  const recentes: string[] = [];
  for (const caminho of estado.recentes) {
    const novo = trocarPrefixo(caminho, de, para, ehPasta) ?? caminho;
    if (!recentes.includes(novo)) recentes.push(novo);
  }
  return { ...copia(estado), abas, ativa, recentes };
}

/**
 * Acompanha uma exclusão: fecha as abas do caminho (ou de dentro da pasta),
 * com a mesma regra de ativa de `fechar`, e tira o caminho dos recentes.
 */
export function removerCaminho(estado: EstadoCasca, caminho: string, ehPasta: boolean): EstadoCasca {
  let resultado = copia(estado);
  for (const id of estado.abas) {
    const daAba = caminhoDaAba(id);
    if (daAba !== null && afetado(daAba, caminho, ehPasta)) resultado = fechar(resultado, id);
  }
  return { ...resultado, recentes: resultado.recentes.filter((c) => !afetado(c, caminho, ehPasta)) };
}

export function serializar(estado: EstadoCasca): string {
  // O modo de tela cheia é transitório: não é persistido.
  return JSON.stringify({
    abas: estado.abas,
    ativa: estado.ativa,
    recentes: estado.recentes,
    esquerdaAberta: estado.esquerdaAberta,
    direitaAberta: estado.direitaAberta,
    larguraEsquerda: estado.larguraEsquerda,
    larguraDireita: estado.larguraDireita,
    visaoEsquerda: estado.visaoEsquerda,
  });
}

/** Reconstrói o estado a partir do texto salvo, descartando o que for inválido. */
export function carregar(texto: string | null): EstadoCasca {
  if (texto === null) return copiaInicial();
  let bruto: unknown;
  try {
    bruto = JSON.parse(texto);
  } catch {
    return copiaInicial();
  }
  if (typeof bruto !== "object" || bruto === null || Array.isArray(bruto)) return copiaInicial();
  const obj = bruto as Record<string, unknown>;

  let abas: IdAba[];
  if (Array.isArray(obj.abas)) {
    abas = [];
    for (const item of obj.abas) {
      if (abas.length >= LIMITE_ABAS) break;
      if (ehIdAba(item) && !abas.includes(item)) abas.push(item);
    }
  } else {
    abas = [...ESTADO_INICIAL.abas];
  }

  const ativa: IdAba | null = ehIdAba(obj.ativa) && abas.includes(obj.ativa) ? obj.ativa : (abas[0] ?? null);

  // Estado salvo antes dos recentes existirem não tem o campo: começa vazio.
  const recentes: string[] = [];
  if (Array.isArray(obj.recentes)) {
    for (const item of obj.recentes) {
      if (recentes.length >= LIMITE_RECENTES) break;
      if (typeof item === "string" && caminhoDeNotaValido(item) && !recentes.includes(item)) {
        recentes.push(item);
      }
    }
  }

  const booleano = (v: unknown, padrao: boolean): boolean => (typeof v === "boolean" ? v : padrao);
  const largura = (v: unknown, padrao: number): number =>
    typeof v === "number" && Number.isFinite(v) ? limitarLargura(v) : limitarLargura(padrao);

  return {
    abas,
    ativa,
    recentes,
    esquerdaAberta: booleano(obj.esquerdaAberta, ESTADO_INICIAL.esquerdaAberta),
    direitaAberta: booleano(obj.direitaAberta, ESTADO_INICIAL.direitaAberta),
    larguraEsquerda: largura(obj.larguraEsquerda, ESTADO_INICIAL.larguraEsquerda),
    larguraDireita: largura(obj.larguraDireita, ESTADO_INICIAL.larguraDireita),
    // A tela cheia nunca é restaurada de uma sessão anterior.
    telaCheia: "nenhum",
    // Estado salvo antes das visões do painel não tem o campo: usa a árvore.
    visaoEsquerda: ehVisaoPainel(obj.visaoEsquerda) ? obj.visaoEsquerda : ESTADO_INICIAL.visaoEsquerda,
  };
}
