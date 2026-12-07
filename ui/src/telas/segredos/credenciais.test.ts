import { describe, expect, it } from "vitest";
import type { SegredoResumo } from "../../api";
import {
  analisarHosts,
  calcularMetricasSegredos,
  cancelarTrocaUsuario,
  casaFiltroTipoSegredoChip,
  contarSegredosPorTipoChip,
  iniciarTrocaUsuario,
  montarAlteracaoSegredo,
  montarNovoSegredo,
  rascunhoParaEdicaoSegredo,
  rascunhoSegredoVazio,
  rotuloAprovacaoSegredo,
  rotuloTipoSegredo,
  usuarioAtualMantido,
  validarFormularioSegredo,
} from "./credenciais";

const BASIC_ORIGINAL: SegredoResumo = {
  nome: "JIRA_SINTETICO",
  tipo: "basic",
  tem_usuario: true,
  descricao: "Conta sintética para testes",
  hosts_permitidos: ["acme.exemplo.invalid", "*.exemplo.invalid"],
  qualquer_host: false,
  acesso_total: false,
  http_localhost: false,
  posicao_url: false,
  posicao_corpo: false,
  aprovacao: "writes",
  criado_em: "2026-11-17T10:00:00.000Z",
  atualizado_em: "2026-11-17T10:00:00.000Z",
  usado_em: null,
};

const TOKEN_ORIGINAL: SegredoResumo = {
  ...BASIC_ORIGINAL,
  nome: "TOKEN_SINTETICO",
  tipo: "token",
  tem_usuario: false,
};

describe("edição de credencial basic", () => {
  it("abre com usuário atual mantido sem expor o valor guardado", () => {
    const rascunho = rascunhoParaEdicaoSegredo(BASIC_ORIGINAL);
    expect(rascunho.usuario).toBe("");
    expect(rascunho.valor).toBe("");
    expect(rascunho.trocandoUsuario).toBe(false);
    expect(usuarioAtualMantido(rascunho, BASIC_ORIGINAL)).toBe(true);
  });

  it("salvar sem mexer em nada retorna null e não dispara gravação desnecessária", () => {
    const rascunho = rascunhoParaEdicaoSegredo(BASIC_ORIGINAL);
    expect(validarFormularioSegredo(rascunho, BASIC_ORIGINAL)).toBeNull();
    expect(montarAlteracaoSegredo(rascunho, BASIC_ORIGINAL)).toBeNull();

    // Mesmo com espaços extras na formatação dos hosts ou descrição, nada mudou de fato.
    const apenasEspacos = {
      ...rascunho,
      descricao: `  ${BASIC_ORIGINAL.descricao}  `,
      hosts: " acme.exemplo.invalid ,  *.exemplo.invalid ",
    };
    expect(montarAlteracaoSegredo(apenasEspacos, BASIC_ORIGINAL)).toBeNull();
  });

  it("editar valor, descrição ou hosts preserva o usuário omitindo o campo usuario", () => {
    const base = rascunhoParaEdicaoSegredo(BASIC_ORIGINAL);

    const soValor = montarAlteracaoSegredo({ ...base, valor: "nova-chave-sintetica" }, BASIC_ORIGINAL);
    expect(soValor).toEqual({ valor: "nova-chave-sintetica" });
    expect("usuario" in (soValor ?? {})).toBe(false);

    const soDescricao = montarAlteracaoSegredo(
      { ...base, descricao: "Descrição atualizada" },
      BASIC_ORIGINAL,
    );
    expect(soDescricao).toEqual({ descricao: "Descrição atualizada" });
    expect("usuario" in (soDescricao ?? {})).toBe(false);

    const soHosts = montarAlteracaoSegredo(
      { ...base, hosts: "novo.exemplo.invalid, api.exemplo.invalid" },
      BASIC_ORIGINAL,
    );
    expect(soHosts).toEqual({
      hosts_permitidos: ["novo.exemplo.invalid", "api.exemplo.invalid"],
    });
    expect("usuario" in (soHosts ?? {})).toBe(false);
  });

  it("trocar usuário explícito envia o novo usuário e cancelar volta a manter o atual", () => {
    const base = rascunhoParaEdicaoSegredo(BASIC_ORIGINAL);

    const emTroca = iniciarTrocaUsuario(base);
    expect(usuarioAtualMantido(emTroca, BASIC_ORIGINAL)).toBe(false);
    expect(emTroca.trocandoUsuario).toBe(true);

    // Se clicar em trocar mas não digitar nada, a validação bloqueia e o payload não envia usuário nulo/vazio.
    expect(validarFormularioSegredo(emTroca, BASIC_ORIGINAL)).toBe(
      'Digite o novo usuário ou clique em "Manter atual".',
    );
    expect(montarAlteracaoSegredo(emTroca, BASIC_ORIGINAL)).toBeNull();

    // Com novo usuário digitado, valida e envia só o usuário novo.
    const digitado = { ...emTroca, usuario: "  novo-usuario-sintetico  " };
    expect(validarFormularioSegredo(digitado, BASIC_ORIGINAL)).toBeNull();
    expect(montarAlteracaoSegredo(digitado, BASIC_ORIGINAL)).toEqual({
      usuario: "novo-usuario-sintetico",
    });

    // Ao cancelar a troca, limpa o digitado e volta ao estado mantido.
    const cancelado = cancelarTrocaUsuario(digitado);
    expect(cancelado.usuario).toBe("");
    expect(cancelado.trocandoUsuario).toBe(false);
    expect(usuarioAtualMantido(cancelado, BASIC_ORIGINAL)).toBe(true);
    expect(montarAlteracaoSegredo(cancelado, BASIC_ORIGINAL)).toBeNull();
  });

  it("nunca envia usuario se a troca não tiver sido acionada explicitamente", () => {
    const base = rascunhoParaEdicaoSegredo(BASIC_ORIGINAL);
    const tentativaSemTroca = { ...base, usuario: "nao-deveria-ir", trocandoUsuario: false };
    expect(montarAlteracaoSegredo(tentativaSemTroca, BASIC_ORIGINAL)).toBeNull();
  });

  it("exige usuário ao converter uma credencial sem usuário para basic", () => {
    const base = rascunhoParaEdicaoSegredo(TOKEN_ORIGINAL);
    const virouBasic = { ...base, tipo: "basic" as const };
    expect(usuarioAtualMantido(virouBasic, TOKEN_ORIGINAL)).toBe(false);
    expect(validarFormularioSegredo(virouBasic, TOKEN_ORIGINAL)).toBe(
      "O usuário é obrigatório para credenciais Basic.",
    );

    const comUsuario = { ...virouBasic, usuario: "usuario-convertido" };
    expect(validarFormularioSegredo(comUsuario, TOKEN_ORIGINAL)).toBeNull();
    expect(montarAlteracaoSegredo(comUsuario, TOKEN_ORIGINAL)).toEqual({
      tipo: "basic",
      usuario: "usuario-convertido",
    });
  });

  it("valida criação de credencial basic e analisarHosts", () => {
    expect(analisarHosts("a.com, b.com\nc.com , ")).toEqual(["a.com", "b.com", "c.com"]);

    const vazio = rascunhoSegredoVazio();
    const novoBasicSemUsuario = {
      ...vazio,
      nome: "NOVO_BASIC",
      tipo: "basic" as const,
      valor: "segredo-sintetico",
    };
    expect(validarFormularioSegredo(novoBasicSemUsuario, null)).toBe(
      "O usuário é obrigatório para credenciais Basic.",
    );

    const novoBasicValido = {
      ...novoBasicSemUsuario,
      usuario: "  usuario-novo  ",
      hosts: "api.exemplo.invalid",
    };
    expect(validarFormularioSegredo(novoBasicValido, null)).toBeNull();
    expect(montarNovoSegredo(novoBasicValido)).toMatchObject({
      nome: "NOVO_BASIC",
      tipo: "basic",
      usuario: "usuario-novo",
      valor: "segredo-sintetico",
      hosts_permitidos: ["api.exemplo.invalid"],
    });
  });
});

describe("métricas e filtros de segredos", () => {
  const lista: SegredoResumo[] = [
    BASIC_ORIGINAL,
    { ...TOKEN_ORIGINAL, aprovacao: "always", hosts_permitidos: ["api.github.com"] },
    {
      ...TOKEN_ORIGINAL,
      nome: "BEARER_SINTETICO",
      tipo: "bearer",
      aprovacao: "never",
      hosts_permitidos: ["acme.exemplo.invalid"],
    },
    {
      ...TOKEN_ORIGINAL,
      nome: "HEADER_SINTETICO",
      tipo: "header",
      aprovacao: "never",
      hosts_permitidos: [],
    },
    {
      ...TOKEN_ORIGINAL,
      nome: "ENV_SINTETICO",
      tipo: "env",
      aprovacao: "writes",
      hosts_permitidos: ["API.GITHUB.COM"],
    },
  ];

  it("calcula KPIs com hosts únicos normalizados e total que exige aprovação", () => {
    expect(calcularMetricasSegredos(lista)).toEqual({
      totalAtivos: 5,
      hostsAutorizados: 3,
      exigemAprovacao: 3,
      valoresOcultosPercentual: 100,
    });
  });

  it("conta e filtra corretamente os chips de tipo, agrupando header e env", () => {
    expect(contarSegredosPorTipoChip(lista)).toEqual({
      "": 5,
      token: 1,
      basic: 1,
      bearer: 1,
      header_env: 2,
    });
    expect(casaFiltroTipoSegredoChip("header", "header_env")).toBe(true);
    expect(casaFiltroTipoSegredoChip("env", "header_env")).toBe(true);
    expect(casaFiltroTipoSegredoChip("token", "header_env")).toBe(false);
    expect(casaFiltroTipoSegredoChip("bearer", "")).toBe(true);
  });

  it("retorna rótulos amigáveis de tipo e aprovação", () => {
    expect(rotuloTipoSegredo("token")).toBe("Token");
    expect(rotuloTipoSegredo("header")).toBe("Header");
    expect(rotuloAprovacaoSegredo("never")).toBe("Automático");
    expect(rotuloAprovacaoSegredo("writes")).toBe("Em gravações");
    expect(rotuloAprovacaoSegredo("always")).toBe("Sempre");
  });
});
