// Lógica pura do formulário de credenciais (sem DOM, window ou @tauri-apps/api).
import type {
  AlteracaoSegredo,
  AprovacaoSegredo,
  NovoSegredo,
  SegredoResumo,
  TipoSegredo,
} from "../../api";
import { validarHostPermitido, validarNomeSegredo } from "../../validacao";

export interface RascunhoSegredo {
  nome: string;
  tipo: TipoSegredo;
  usuario: string;
  /** Quando `true` na edição de uma credencial que já tem usuário, o usuário digitado substitui o atual. */
  trocandoUsuario: boolean;
  valor: string;
  descricao: string;
  hosts: string;
  qualquer_host: boolean;
  acesso_total: boolean;
  http_localhost: boolean;
  posicao_url: boolean;
  posicao_corpo: boolean;
  aprovacao: AprovacaoSegredo;
}

export function analisarHosts(texto: string): string[] {
  return texto
    .split(/[,\n]/)
    .map((h) => h.trim())
    .filter((h) => h.length > 0);
}

export function rascunhoSegredoVazio(): RascunhoSegredo {
  return {
    nome: "",
    tipo: "token",
    usuario: "",
    trocandoUsuario: false,
    valor: "",
    descricao: "",
    hosts: "",
    qualquer_host: false,
    acesso_total: false,
    http_localhost: false,
    posicao_url: false,
    posicao_corpo: false,
    aprovacao: "never",
  };
}

export function rascunhoParaEdicaoSegredo(segredo: SegredoResumo): RascunhoSegredo {
  return {
    nome: segredo.nome,
    tipo: segredo.tipo,
    // O usuário existente nunca chega à interface (Princípio I).
    usuario: "",
    trocandoUsuario: false,
    valor: "",
    descricao: segredo.descricao,
    hosts: segredo.hosts_permitidos.join(", "),
    qualquer_host: segredo.qualquer_host,
    acesso_total: segredo.acesso_total,
    http_localhost: segredo.http_localhost,
    posicao_url: segredo.posicao_url,
    posicao_corpo: segredo.posicao_corpo,
    aprovacao: segredo.aprovacao,
  };
}

/**
 * Indica se o campo Usuário está no estado protegido em que o usuário guardado no cofre
 * é mantido sem exibir ou reenviar o valor.
 */
export function usuarioAtualMantido(
  rascunho: RascunhoSegredo,
  original: SegredoResumo | null,
): boolean {
  return (
    original !== null &&
    rascunho.tipo === "basic" &&
    original.tem_usuario &&
    !rascunho.trocandoUsuario
  );
}

/** Ativa explicitamente a troca de usuário na edição, limpando o campo para nova digitação. */
export function iniciarTrocaUsuario(rascunho: RascunhoSegredo): RascunhoSegredo {
  return {
    ...rascunho,
    trocandoUsuario: true,
    usuario: "",
  };
}

/** Cancela a troca e volta a manter o usuário já guardado no cofre. */
export function cancelarTrocaUsuario(rascunho: RascunhoSegredo): RascunhoSegredo {
  return {
    ...rascunho,
    trocandoUsuario: false,
    usuario: "",
  };
}

/** Valida o formulário antes de criar ou atualizar uma credencial. */
export function validarFormularioSegredo(
  rascunho: RascunhoSegredo,
  original: SegredoResumo | null,
): string | null {
  const erroNome = validarNomeSegredo(rascunho.nome.trim());
  if (erroNome) {
    return erroNome;
  }

  const hosts = analisarHosts(rascunho.hosts);
  for (const host of hosts) {
    const erroHost = validarHostPermitido(host);
    if (erroHost) {
      return `Host inválido "${host}": ${erroHost}`;
    }
  }

  if (original === null) {
    if (rascunho.tipo === "basic" && rascunho.usuario.trim().length === 0) {
      return "O usuário é obrigatório para credenciais Basic.";
    }
    if (rascunho.valor.trim().length === 0) {
      return "O valor do segredo é obrigatório.";
    }
    return null;
  }

  if (rascunho.tipo === "basic") {
    if (!original.tem_usuario && rascunho.usuario.trim().length === 0) {
      return "O usuário é obrigatório para credenciais Basic.";
    }
    if (original.tem_usuario && rascunho.trocandoUsuario && rascunho.usuario.trim().length === 0) {
      return 'Digite o novo usuário ou clique em "Manter atual".';
    }
  }

  return null;
}

/** Monta o payload de criação de uma nova credencial. */
export function montarNovoSegredo(rascunho: RascunhoSegredo): NovoSegredo {
  return {
    nome: rascunho.nome.trim(),
    tipo: rascunho.tipo,
    usuario: rascunho.tipo === "basic" ? rascunho.usuario.trim() || null : null,
    valor: rascunho.valor,
    descricao: rascunho.descricao.trim(),
    hosts_permitidos: analisarHosts(rascunho.hosts),
    qualquer_host: rascunho.qualquer_host,
    acesso_total: rascunho.acesso_total,
    http_localhost: rascunho.http_localhost,
    posicao_url: rascunho.posicao_url,
    posicao_corpo: rascunho.posicao_corpo,
    aprovacao: rascunho.aprovacao,
  };
}

function listasIguais(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((item, indice) => item === b[indice]);
}

/**
 * Monta o payload parcial de edição (`AlteracaoSegredo`) ou devolve `null` quando nada mudou.
 *
 * Para credenciais `basic` com usuário guardado, o campo `usuario` só é incluído quando a troca
 * foi acionada explicitamente e um novo usuário não vazio foi digitado; caso contrário permanece
 * ausente (`undefined`), evitando sobrescrever ou apagar o usuário no cofre.
 */
export function montarAlteracaoSegredo(
  rascunho: RascunhoSegredo,
  original: SegredoResumo,
): AlteracaoSegredo | null {
  const alteracao: AlteracaoSegredo = {};
  let mudou = false;

  if (rascunho.tipo !== original.tipo) {
    alteracao.tipo = rascunho.tipo;
    mudou = true;
  }

  const usuarioLimpo = rascunho.usuario.trim();
  const podeEnviarNovoUsuario =
    rascunho.tipo === "basic" &&
    (!original.tem_usuario || rascunho.trocandoUsuario) &&
    usuarioLimpo.length > 0;
  if (podeEnviarNovoUsuario) {
    alteracao.usuario = usuarioLimpo;
    mudou = true;
  }

  if (rascunho.valor.trim().length > 0) {
    alteracao.valor = rascunho.valor;
    mudou = true;
  }

  const descricaoLimpa = rascunho.descricao.trim();
  if (descricaoLimpa !== original.descricao) {
    alteracao.descricao = descricaoLimpa;
    mudou = true;
  }

  const hosts = analisarHosts(rascunho.hosts);
  if (!listasIguais(hosts, original.hosts_permitidos)) {
    alteracao.hosts_permitidos = hosts;
    mudou = true;
  }

  if (rascunho.qualquer_host !== original.qualquer_host) {
    alteracao.qualquer_host = rascunho.qualquer_host;
    mudou = true;
  }
  if (rascunho.acesso_total !== original.acesso_total) {
    alteracao.acesso_total = rascunho.acesso_total;
    mudou = true;
  }
  if (rascunho.http_localhost !== original.http_localhost) {
    alteracao.http_localhost = rascunho.http_localhost;
    mudou = true;
  }
  if (rascunho.posicao_url !== original.posicao_url) {
    alteracao.posicao_url = rascunho.posicao_url;
    mudou = true;
  }
  if (rascunho.posicao_corpo !== original.posicao_corpo) {
    alteracao.posicao_corpo = rascunho.posicao_corpo;
    mudou = true;
  }
  if (rascunho.aprovacao !== original.aprovacao) {
    alteracao.aprovacao = rascunho.aprovacao;
    mudou = true;
  }

  return mudou ? alteracao : null;
}

export type FiltroTipoSegredoChip = "" | "token" | "basic" | "bearer" | "header_env";

export interface MetricasSegredos {
  totalAtivos: number;
  hostsAutorizados: number;
  exigemAprovacao: number;
  valoresOcultosPercentual: number;
}

/** Calcula os indicadores da faixa de resumo da tela de Segredos. */
export function calcularMetricasSegredos(segredos: readonly SegredoResumo[]): MetricasSegredos {
  const hostsUnicos = new Set<string>();
  let exigemAprovacao = 0;

  for (const segredo of segredos) {
    if (segredo.aprovacao !== "never") {
      exigemAprovacao += 1;
    }
    for (const host of segredo.hosts_permitidos) {
      const limpo = host.trim().toLowerCase();
      if (limpo) hostsUnicos.add(limpo);
    }
  }

  return {
    totalAtivos: segredos.length,
    hostsAutorizados: hostsUnicos.size,
    exigemAprovacao,
    valoresOcultosPercentual: 100,
  };
}

/** Verifica se o tipo de um segredo corresponde ao chip de filtro selecionado. */
export function casaFiltroTipoSegredoChip(
  tipo: TipoSegredo,
  filtro: FiltroTipoSegredoChip,
): boolean {
  if (filtro === "") return true;
  if (filtro === "header_env") return tipo === "header" || tipo === "env";
  return tipo === filtro;
}

/** Conta quantos segredos pertencem a cada chip de filtro por tipo. */
export function contarSegredosPorTipoChip(
  segredos: readonly SegredoResumo[],
): Record<FiltroTipoSegredoChip, number> {
  const contagem: Record<FiltroTipoSegredoChip, number> = {
    "": segredos.length,
    token: 0,
    basic: 0,
    bearer: 0,
    header_env: 0,
  };

  for (const s of segredos) {
    if (s.tipo === "header" || s.tipo === "env") {
      contagem.header_env += 1;
    } else {
      contagem[s.tipo] += 1;
    }
  }

  return contagem;
}

/** Rótulo amigável para o tipo de segredo. */
export function rotuloTipoSegredo(tipo: TipoSegredo): string {
  switch (tipo) {
    case "token":
      return "Token";
    case "basic":
      return "Basic";
    case "bearer":
      return "Bearer";
    case "header":
      return "Header";
    case "env":
      return "Env";
  }
}

/** Rótulo amigável para a política de aprovação do segredo. */
export function rotuloAprovacaoSegredo(aprovacao: AprovacaoSegredo): string {
  switch (aprovacao) {
    case "never":
      return "Automático";
    case "writes":
      return "Em gravações";
    case "always":
      return "Sempre";
  }
}
