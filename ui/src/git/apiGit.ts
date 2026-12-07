import { chamarComando } from "../transporte/ipc";

export type ProvedorRepo = "github" | "bitbucket" | "outro";
export type EstrategiaPull = "merge" | "rebase" | "ff-only";
export type ModoSync = "intervalo" | "apos_edicao";
export type ModoFiltro = "excluir" | "incluir";
export type PausadoPor = "conflito";
export type GatilhoSync = "intervalo" | "apos_edicao" | "abertura" | "manual";
export type ResultadoSync = "ok" | "sem_mudancas" | "conflito" | "falhou";

export interface ConfigSyncRepo {
  ativo: boolean;
  modo: ModoSync;
  minutos: number;
  pull_ao_abrir: boolean;
  fazer_pull: boolean;
  fazer_push: boolean;
  ativado_em?: string | null;
  confirmacao?: string | null;
  pausado_por?: PausadoPor | null;
  ultima_rodada_em?: string | null;
}

export interface FiltrosSyncRepo {
  modo: ModoFiltro;
  globs: string[];
}

export interface RepositorioCadastrado {
  id: string;
  nome: string;
  pasta: string;
  limitar_a_pasta: boolean;
  remoto: string;
  provedor: ProvedorRepo;
  secret?: string | null;
  branch: string;
  estrategia_pull: EstrategiaPull;
  preparar_tudo_se_vazio: boolean;
  sync: ConfigSyncRepo;
  filtros: FiltrosSyncRepo;
  modelo_mensagem: string;
  submodulos: boolean;
  acesso_conferido_em?: string | null;
}

export interface AmbienteGit {
  disponivel: boolean;
  versao: string | null;
  mensagem: string | null;
  instalando?: boolean;
  progresso?: number | null;
  etapa?: string | null;
  caminho?: string | null;
}

export interface InspecaoPasta {
  pasta: string;
  eh_repositorio: boolean;
  raiz_repositorio: string | null;
  eh_subpasta: boolean;
  nome_sugerido: string;
  branch: string | null;
  remoto: string | null;
  url_remoto: string | null;
  provedor: ProvedorRepo;
}

export interface PedidoInitRepositorio {
  pasta: string;
  nome?: string | null;
  branch_inicial?: string | null;
  url_remoto?: string | null;
  secret?: string | null;
}

export interface PedidoClonarRepositorio {
  url: string;
  pasta_destino: string;
  nome?: string | null;
  secret?: string | null;
  branch?: string | null;
}

export interface ResultadoConferenciaAcesso {
  ok: boolean;
  credencial_usada: string;
  mensagem: string;
  branches_remotas: string[];
  secret_falhou?: string | null;
  url_remoto?: string | null;
}

export interface ItemMudancaUi {
  caminho: string;
  codigo: string;
  origem?: string | null;
  rastreado: boolean;
  protegido: boolean;
}

export interface StatusPainelGit {
  repositorio_id: string;
  nome: string;
  branch: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  limpo: boolean;
  limitacao_pasta: string | null;
  preparados: ItemMudancaUi[];
  alteracoes: ItemMudancaUi[];
  em_conflito: ItemMudancaUi[];
  tem_protegidos_pendentes: boolean;
}

export interface ResultadoPreparar {
  preparados: number;
  protegidos_ignorados: string[];
}

export interface ResultadoCommitPainel {
  hash: string;
  hash_curto: string;
  mensagem: string;
  arquivos: number;
  protegidos_ignorados: string[];
}

export interface ResultadoPullPainel {
  ok: boolean;
  conflitos: string[];
  mensagem: string;
  resumo: string;
}

export interface ResultadoPushPainel {
  ok: boolean;
  precisa_upstream: boolean;
  mensagem: string;
  resumo: string;
}

export interface PreviaDiffArquivo {
  caminho: string;
  protegido: boolean;
  diff: string;
  truncado: boolean;
}

export interface RodadaSync {
  id: string;
  repositorio_id: string;
  inicio: string;
  fim: string;
  gatilho: GatilhoSync;
  resultado: ResultadoSync;
  commit?: string | null;
  arquivos: number;
  erro?: string | null;
  stash_mantido: boolean;
}

export interface RespostaRodadaSync {
  rodada: RodadaSync;
  conflitos: string[];
  protegidos_ignorados: string[];
  pausado_por_conflito: boolean;
}

export interface EventoStatusMudou {
  repositorio_id: string;
}

export interface EventoSyncRodada {
  repositorio_id: string;
  gatilho: GatilhoSync;
  resultado: ResultadoSync;
  commit: string | null;
  arquivos: number;
  erro: string | null;
  stash_mantido: boolean;
}

export interface EventoConflitoGit {
  repositorio_id: string;
  nome_repositorio: string;
  arquivos: string[];
}

export const EVENTO_GIT_STATUS = "git://status-mudou";
export const EVENTO_GIT_SYNC_RODADA = "git://sync-rodada";
export const EVENTO_GIT_CONFLITO = "git://conflito";
export const EVENTO_GIT_AMBIENTE = "git://ambiente";

export const gitVerificarAmbiente = () => chamarComando<AmbienteGit>("git_verificar_ambiente");
export const gitInstalarSeAusente = () => chamarComando<AmbienteGit>("git_instalar_se_ausente");
export const gitListarRepositorios = () => chamarComando<RepositorioCadastrado[]>("git_repositorios_listar");
export const gitSalvarRepositorio = (repositorio: RepositorioCadastrado) =>
  chamarComando<RepositorioCadastrado>("git_repositorio_salvar", { repositorio });
export const gitRemoverRepositorio = (id: string) => chamarComando<boolean>("git_repositorio_remover", { id });
export const gitInspecionarPasta = (pasta: string) => chamarComando<InspecaoPasta>("git_inspecionar_pasta", { pasta });
export const gitIniciarRepositorio = (pedido: PedidoInitRepositorio) =>
  chamarComando<RepositorioCadastrado>("git_init", { pedido });
export const gitValidarUrlRemoto = (url: string, secret?: string | null) =>
  chamarComando<ResultadoConferenciaAcesso>("git_validar_url_remoto", {
    url,
    secret: secret || null,
  });
export const gitClonarRepositorio = (pedido: PedidoClonarRepositorio) =>
  chamarComando<RepositorioCadastrado>("git_clonar", { pedido });
export const gitConferirAcesso = (repositorio: RepositorioCadastrado) =>
  chamarComando<ResultadoConferenciaAcesso>("git_conferir_acesso", { repositorio });
export const gitStatusUi = (repositorioId: string) =>
  chamarComando<StatusPainelGit>("git_status_ui", { repositorioId });
export const gitDiffArquivoUi = (repositorioId: string, caminho: string, staged: boolean) =>
  chamarComando<PreviaDiffArquivo>("git_diff_arquivo_ui", { repositorioId, caminho, staged });
export const gitPreparar = (
  repositorioId: string,
  caminhos: string[],
  todos: boolean,
  incluirProtegidos = false,
) =>
  chamarComando<ResultadoPreparar>("git_preparar", {
    repositorioId,
    caminhos,
    todos,
    incluirProtegidos,
  });
export const gitDespreparar = (repositorioId: string, caminhos: string[], todos: boolean) =>
  chamarComando<number>("git_despreparar", { repositorioId, caminhos, todos });
export const gitDescartar = (repositorioId: string, caminhos: string[]) =>
  chamarComando<number>("git_descartar", { repositorioId, caminhos });
export const gitCommitUi = (repositorioId: string, mensagem: string) =>
  chamarComando<ResultadoCommitPainel>("git_commit_ui", { repositorioId, mensagem });
export const gitPullUi = (repositorioId: string) =>
  chamarComando<ResultadoPullPainel>("git_pull_ui", { repositorioId });
export const gitPushUi = (repositorioId: string, configurarUpstream = false) =>
  chamarComando<ResultadoPushPainel>("git_push_ui", { repositorioId, configurarUpstream });
export const gitSyncAgora = (repositorioId: string) =>
  chamarComando<RespostaRodadaSync>("git_sync_agora", { repositorioId });
export const gitSyncTextoConfirmacao = (repositorioId: string) =>
  chamarComando<string>("git_sync_texto_confirmacao", { repositorioId });
export const gitSyncValidarRemoto = (repositorioId: string) =>
  chamarComando<ResultadoConferenciaAcesso>("git_sync_validar_remoto", { repositorioId });
export const gitSyncLigar = (repositorioId: string, confirmacao?: string) =>
  chamarComando<RepositorioCadastrado>("git_sync_ligar", { repositorioId, confirmacao: confirmacao ?? null });
export const gitSyncDesligar = (repositorioId: string) =>
  chamarComando<RepositorioCadastrado>("git_sync_desligar", { repositorioId });
export const gitSyncRetomar = (repositorioId: string) =>
  chamarComando<RepositorioCadastrado>("git_sync_retomar", { repositorioId });
export const gitSyncRodadasListar = (repositorioId: string, limite = 50) =>
  chamarComando<RodadaSync[]>("git_sync_rodadas_listar", { repositorioId, limite });
export const gitNotificarEdicao = (caminho: string, pendente: boolean) =>
  chamarComando<void>("git_notificar_edicao", { caminho, pendente });
export const gitSecretsDisponiveis = () => chamarComando<string[]>("git_secrets_disponiveis");

// ---------------------------------------------------------------------------
// AIE-231: Histórico de commits, Diff lado a lado, Trechos e Versões de arquivo
// ---------------------------------------------------------------------------

export interface CommitHistoricoUi {
  hash: string;
  hash_curto: string;
  assunto: string;
  corpo: string;
  autor: string;
  email: string;
  data: string;
  pais: string[];
  refs: string[];
}

export interface PaginaCommitsUi {
  commits: CommitHistoricoUi[];
  tem_mais: boolean;
  skip: number;
  limite: number;
}

export interface ArquivoCommitUi {
  caminho: string;
  origem?: string | null;
  status: string;
  adicionadas: number | null;
  removidas: number | null;
  binario: boolean;
}

export interface ResultadoReverterCommit {
  novo_hash: string;
  novo_hash_curto: string;
  mensagem: string;
}

export type TipoLinhaDiff = "contexto" | "adicionada" | "removida" | "info";

export interface LinhaDiff {
  tipo: TipoLinhaDiff;
  texto: string;
  linha_antiga: number | null;
  linha_nova: number | null;
}

export interface TrechoDiff {
  indice: number;
  cabecalho: string;
  inicio_antigo: number;
  qtd_antigo: number;
  inicio_novo: number;
  qtd_novo: number;
  linhas: LinhaDiff[];
  patch: string;
}

export type ModoDiffUi = "worktree" | "staged" | "entre_commits";
export type AcaoTrecho = "preparar" | "despreparar" | "desfazer";

export interface DiffCompletoUi {
  caminho: string;
  modo: ModoDiffUi;
  rotulo_antes: string;
  rotulo_depois: string;
  texto_antes: string;
  texto_depois: string;
  trechos: TrechoDiff[];
  eh_binario: boolean;
  eh_novo: boolean;
  eh_apagado: boolean;
  protegido: boolean;
  truncado: boolean;
  sem_diferencas: boolean;
}

export interface CopiaLocalVersaoUi {
  id: string;
  momento_ms: number;
  tamanho: number;
}

export interface VersaoArquivoGit {
  versao: string;
  numero: number;
  hash: string;
  hash_curto: string;
  data_iso: string;
  timestamp_ms: number;
  tamanho: number;
  autor: string;
  assunto: string;
  caminho_na_versao: string;
  eh_atual: boolean;
}

export interface HistoricoVersaoArquivoUi {
  caminho: string;
  caminho_absoluto: string;
  em_repositorio: boolean;
  repositorio_id: string | null;
  repositorio_nome: string | null;
  pasta_sugerida: string;
  caminho_no_repo: string | null;
  protegido: boolean;
  copias_locais: CopiaLocalVersaoUi[];
  versoes_git: VersaoArquivoGit[];
  total_versoes_git: number;
  tem_mais: boolean;
}

export interface ConteudoVersaoUi {
  conteudo: string;
  conteudo_atual: string;
}

export const gitLogUi = (
  repositorioId: string,
  opcoes?: { skip?: number; limite?: number; busca?: string; autor?: string; caminho?: string },
) =>
  chamarComando<PaginaCommitsUi>("git_log_ui", {
    repositorioId,
    skip: opcoes?.skip ?? 0,
    limite: opcoes?.limite ?? 20,
    busca: opcoes?.busca ?? null,
    autor: opcoes?.autor ?? null,
    caminho: opcoes?.caminho ?? null,
  });

export const gitCommitArquivosUi = (repositorioId: string, hash: string) =>
  chamarComando<ArquivoCommitUi[]>("git_commit_arquivos_ui", { repositorioId, hash });

export const gitReverterCommitUi = (repositorioId: string, hash: string) =>
  chamarComando<ResultadoReverterCommit>("git_reverter_commit_ui", { repositorioId, hash });

export const gitDiffCompletoUi = (
  repositorioId: string,
  caminho: string,
  modo: ModoDiffUi,
  opcoes?: { base?: string | null; head?: string | null; ignorarEspacos?: boolean },
) =>
  chamarComando<DiffCompletoUi>("git_diff_completo_ui", {
    repositorioId,
    caminho,
    modo,
    base: opcoes?.base ?? null,
    head: opcoes?.head ?? null,
    ignorarEspacos: opcoes?.ignorarEspacos ?? false,
  });

export const gitTrecho = (repositorioId: string, patch: string, acao: AcaoTrecho) =>
  chamarComando<void>("git_trecho", { repositorioId, patch, acao });

export const gitVersoesArquivoListar = (caminho: string, skip = 0, limite = 50) =>
  chamarComando<HistoricoVersaoArquivoUi>("git_versoes_arquivo_listar", { caminho, skip, limite });

export const gitVersaoArquivoLer = (params: {
  caminho: string;
  origem: "git" | "local";
  repositorioId?: string | null;
  hash?: string | null;
  caminhoNaVersao?: string | null;
  idLocal?: string | null;
}) =>
  chamarComando<ConteudoVersaoUi>("git_versao_arquivo_ler", {
    caminho: params.caminho,
    origem: params.origem,
    repositorioId: params.repositorioId ?? null,
    hash: params.hash ?? null,
    caminhoNaVersao: params.caminhoNaVersao ?? null,
    idLocal: params.idLocal ?? null,
  });

export const gitVersaoArquivoRestaurar = (params: {
  caminho: string;
  origem: "git" | "local";
  repositorioId?: string | null;
  hash?: string | null;
  caminhoNaVersao?: string | null;
  idLocal?: string | null;
}) =>
  chamarComando<void>("git_versao_arquivo_restaurar", {
    caminho: params.caminho,
    origem: params.origem,
    repositorioId: params.repositorioId ?? null,
    hash: params.hash ?? null,
    caminhoNaVersao: params.caminhoNaVersao ?? null,
    idLocal: params.idLocal ?? null,
  });

export const gitVersaoArquivoSalvarCopia = (params: {
  caminho: string;
  rotuloVersao: string;
  origem: "git" | "local";
  repositorioId?: string | null;
  hash?: string | null;
  caminhoNaVersao?: string | null;
  idLocal?: string | null;
}) =>
  chamarComando<string>("git_versao_arquivo_salvar_copia", {
    caminho: params.caminho,
    rotuloVersao: params.rotuloVersao,
    origem: params.origem,
    repositorioId: params.repositorioId ?? null,
    hash: params.hash ?? null,
    caminhoNaVersao: params.caminhoNaVersao ?? null,
    idLocal: params.idLocal ?? null,
  });

// ---------------------------------------------------------------------------
// AIE-232: Git no editor (contexto, marcas, blame, marcar resolvido)
// ---------------------------------------------------------------------------

export interface ContextoGitEditor {
  em_repositorio: boolean;
  repositorio_id: string | null;
  repositorio_nome: string | null;
  caminho_relativo: string | null;
}

export type TipoMarcaLinha = "adicionada" | "alterada" | "removida";

export interface MarcaLinhaEditor {
  linha: number;
  tipo: TipoMarcaLinha;
  indice_trecho: number;
}

export interface MarcasArquivoEditor {
  caminho: string;
  marcas: MarcaLinhaEditor[];
  trechos: TrechoDiff[];
}

export interface LinhaBlameEditor {
  linha: number;
  hash: string;
  hash_curto: string;
  autor: string;
  iniciais: string;
  data_iso: string;
  data_curta: string;
  idade_dias: number;
  resumo: string;
  nao_commitada: boolean;
}

export interface BlameArquivoEditor {
  caminho: string;
  linhas: LinhaBlameEditor[];
  truncado: boolean;
}

export const gitEditorContexto = (caminho: string) =>
  chamarComando<ContextoGitEditor>("git_editor_contexto", { caminho });

export const gitEditorMarcas = (repositorioId: string, caminhoRelativo: string) =>
  chamarComando<MarcasArquivoEditor>("git_editor_marcas", { repositorioId, caminhoRelativo });

export const gitEditorBlame = (repositorioId: string, caminhoRelativo: string) =>
  chamarComando<BlameArquivoEditor>("git_editor_blame", { repositorioId, caminhoRelativo });

export const gitEditorMarcarResolvido = (repositorioId: string, caminhoRelativo: string) =>
  chamarComando<void>("git_editor_marcar_resolvido", { repositorioId, caminhoRelativo });

// ---------------------------------------------------------------------------
// AIE-233: Gerenciar repositório (branches, PR remota, stashes, remotos,
// .gitignore, abrir no provedor e apagar repositório)
// ---------------------------------------------------------------------------

export interface BranchGerenciarUi {
  nome: string;
  remota: boolean;
  atual: boolean;
  mesclada: boolean;
  sem_remota: boolean;
  upstream: string | null;
  a_frente: number;
  atras: number;
  hash_curto: string;
  ultimo_commit: string;
  data_iso: string;
}

export interface ListaBranchesUi {
  atual: string | null;
  eh_projeto_jira: boolean;
  nome_projeto_jira: string | null;
  tem_alteracoes_locais: boolean;
  locais: BranchGerenciarUi[];
  remotas: BranchGerenciarUi[];
}

export interface ResultadoTrocaBranch {
  branch: string;
  stash_criado: boolean;
}

export interface DestinoGitflowPr {
  origem: string;
  destino: string;
  destinos_possiveis: string[];
  provedor: string | null;
  nome_provedor: string | null;
  pode_abrir_pr: boolean;
  motivo_indisponivel: string | null;
  titulo_sugerido: string;
}

export interface ResultadoPrApagarRemota {
  numero: number;
  url: string;
  origem: string;
  destino: string;
  provedor: string;
  fechar_origem_ativo: boolean;
}

export interface ItemStashUi {
  indice: number;
  referencia: string;
  mensagem: string;
  branch: string;
  data_iso: string;
  arquivos_count: number;
  origem: string;
  eh_sync_auto: boolean;
  arquivos: string[];
}

export interface ListaStashesUi {
  stashes: ItemStashUi[];
  tem_stash_sync_pendente: boolean;
}

export interface RemotoGerenciarUi {
  nome: string;
  url_fetch: string;
  url_push: string;
  eh_padrao_sync: boolean;
}

export interface EstadoGitignoreUi {
  existe: boolean;
  caminho: string;
  conteudo: string;
}

export interface ResultadoAdicionarGitignore {
  adicionado: boolean;
  ja_existia: boolean;
  ja_rastreado: boolean;
  conteudo: string;
}

export interface LinksProvedorUi {
  provedor: string | null;
  nome_provedor: string | null;
  url_repositorio: string | null;
  url_branch: string | null;
  url_commits: string | null;
  url_prs: string | null;
  url_arquivo: string | null;
  url_historico_arquivo: string | null;
}

export interface ResultadoApagarRepositorio {
  pasta: string;
  enviou_para_lixeira: boolean;
  descadastrado: boolean;
}

export const gitBranchesListar = (repositorioId: string) =>
  chamarComando<ListaBranchesUi>("git_branches_listar", { repositorioId });

export const gitBranchTrocar = (
  repositorioId: string,
  branch: string,
  remota: boolean,
  guardarEmStash: boolean,
) =>
  chamarComando<ResultadoTrocaBranch>("git_branch_trocar", {
    repositorioId,
    branch,
    remota,
    guardarEmStash,
  });

export const gitBranchCriar = (
  repositorioId: string,
  nome: string,
  base: string | null,
  trocar: boolean,
) =>
  chamarComando<string>("git_branch_criar", {
    repositorioId,
    nome,
    base,
    trocar,
  });

export const gitBranchApagarLocal = (repositorioId: string, nome: string, forcar = false) =>
  chamarComando<void>("git_branch_apagar_local", { repositorioId, nome, forcar });

export const gitBranchCalcularPrRemota = (repositorioId: string, branch: string) =>
  chamarComando<DestinoGitflowPr>("git_branch_calcular_pr_remota", { repositorioId, branch });

export const gitBranchAbrirPrRemota = (params: {
  repositorioId: string;
  origem: string;
  destino: string;
  titulo: string;
  descricao?: string | null;
}) =>
  chamarComando<ResultadoPrApagarRemota>("git_branch_abrir_pr_remota", {
    repositorioId: params.repositorioId,
    origem: params.origem,
    destino: params.destino,
    titulo: params.titulo,
    descricao: params.descricao ?? null,
  });

export const gitStashesListar = (repositorioId: string) =>
  chamarComando<ListaStashesUi>("git_stashes_listar", { repositorioId });

export const gitStashAplicar = (repositorioId: string, referencia: string, remover: boolean) =>
  chamarComando<string>("git_stash_aplicar", { repositorioId, referencia, remover });

export const gitStashDescartar = (repositorioId: string, referencia: string) =>
  chamarComando<void>("git_stash_descartar", { repositorioId, referencia });

export const gitRemotosListar = (repositorioId: string) =>
  chamarComando<RemotoGerenciarUi[]>("git_remotos_listar", { repositorioId });

export const gitRemotoAdicionar = (repositorioId: string, nome: string, url: string) =>
  chamarComando<void>("git_remoto_adicionar", { repositorioId, nome, url });

export const gitRemotoEditar = (repositorioId: string, nome: string, url: string) =>
  chamarComando<void>("git_remoto_editar", { repositorioId, nome, url });

export const gitRemotoRemover = (repositorioId: string, nome: string) =>
  chamarComando<void>("git_remoto_remover", { repositorioId, nome });

export const gitGitignoreLer = (repositorioId: string) =>
  chamarComando<EstadoGitignoreUi>("git_gitignore_ler", { repositorioId });

export const gitGitignoreSalvar = (repositorioId: string, conteudo: string) =>
  chamarComando<void>("git_gitignore_salvar", { repositorioId, conteudo });

export const gitGitignoreAdicionar = (repositorioId: string, caminhoRelativo: string) =>
  chamarComando<ResultadoAdicionarGitignore>("git_gitignore_adicionar", {
    repositorioId,
    caminhoRelativo,
  });

export const gitProvedorLinks = (repositorioId: string, arquivoAtual?: string | null) =>
  chamarComando<LinksProvedorUi>("git_provedor_links", {
    repositorioId,
    arquivoAtual: arquivoAtual ?? null,
  });

export const gitProvedorAbrirUrl = (url: string) =>
  chamarComando<void>("git_provedor_abrir_url", { url });

export const gitRepositorioApagar = (repositorioId: string, confirmacaoNome: string) =>
  chamarComando<ResultadoApagarRepositorio>("git_repositorio_apagar", {
    repositorioId,
    confirmacaoNome,
  });

/** Porta de transporte do módulo Git Workspace (injetável em testes Vitest Node). */
export interface AdaptadorGit {
  verificarAmbiente: () => Promise<AmbienteGit>;
  instalarSeAusente: () => Promise<AmbienteGit>;
  listarRepositorios: () => Promise<RepositorioCadastrado[]>;
  salvarRepositorio: (repositorio: RepositorioCadastrado) => Promise<RepositorioCadastrado>;
  removerRepositorio: (id: string) => Promise<boolean>;
  inspecionarPasta: (pasta: string) => Promise<InspecaoPasta>;
  iniciarRepositorio: (pedido: PedidoInitRepositorio) => Promise<RepositorioCadastrado>;
  validarUrlRemoto: (url: string, secret?: string | null) => Promise<ResultadoConferenciaAcesso>;
  clonarRepositorio: (pedido: PedidoClonarRepositorio) => Promise<RepositorioCadastrado>;
  conferirAcesso: (repositorio: RepositorioCadastrado) => Promise<ResultadoConferenciaAcesso>;
  statusUi: (repositorioId: string) => Promise<StatusPainelGit>;
  diffArquivoUi: (repositorioId: string, caminho: string, staged: boolean) => Promise<PreviaDiffArquivo>;
  preparar: (
    repositorioId: string,
    caminhos: string[],
    todos: boolean,
    incluirProtegidos?: boolean,
  ) => Promise<ResultadoPreparar>;
  despreparar: (repositorioId: string, caminhos: string[], todos: boolean) => Promise<number>;
  descartar: (repositorioId: string, caminhos: string[]) => Promise<number>;
  commitUi: (repositorioId: string, mensagem: string) => Promise<ResultadoCommitPainel>;
  pullUi: (repositorioId: string) => Promise<ResultadoPullPainel>;
  pushUi: (repositorioId: string, configurarUpstream?: boolean) => Promise<ResultadoPushPainel>;
  syncAgora: (repositorioId: string) => Promise<RespostaRodadaSync>;
  syncTextoConfirmacao: (repositorioId: string) => Promise<string>;
  syncValidarRemoto: (repositorioId: string) => Promise<ResultadoConferenciaAcesso>;
  syncLigar: (repositorioId: string, confirmacao?: string) => Promise<RepositorioCadastrado>;
  syncDesligar: (repositorioId: string) => Promise<RepositorioCadastrado>;
  syncRetomar: (repositorioId: string) => Promise<RepositorioCadastrado>;
  syncRodadasListar: (repositorioId: string, limite?: number) => Promise<RodadaSync[]>;
  secretsDisponiveis: () => Promise<string[]>;
  logUi: (
    repositorioId: string,
    opcoes?: { skip?: number; limite?: number; busca?: string; autor?: string; caminho?: string },
  ) => Promise<PaginaCommitsUi>;
  commitArquivosUi: (repositorioId: string, hash: string) => Promise<ArquivoCommitUi[]>;
  reverterCommitUi: (repositorioId: string, hash: string) => Promise<ResultadoReverterCommit>;
  diffCompletoUi: (
    repositorioId: string,
    caminho: string,
    modo: ModoDiffUi,
    opcoes?: { base?: string | null; head?: string | null; ignorarEspacos?: boolean },
  ) => Promise<DiffCompletoUi>;
  trecho: (repositorioId: string, patch: string, acao: AcaoTrecho) => Promise<void>;
  branchesListar: (repositorioId: string) => Promise<ListaBranchesUi>;
  branchTrocar: (
    repositorioId: string,
    branch: string,
    remota: boolean,
    guardarEmStash: boolean,
  ) => Promise<ResultadoTrocaBranch>;
  branchCriar: (
    repositorioId: string,
    nome: string,
    base: string | null,
    trocar: boolean,
  ) => Promise<string>;
  branchApagarLocal: (repositorioId: string, nome: string, forcar?: boolean) => Promise<void>;
  branchCalcularPrRemota: (repositorioId: string, branch: string) => Promise<DestinoGitflowPr>;
  branchAbrirPrRemota: (params: {
    repositorioId: string;
    origem: string;
    destino: string;
    titulo: string;
    descricao?: string | null;
  }) => Promise<ResultadoPrApagarRemota>;
  stashesListar: (repositorioId: string) => Promise<ListaStashesUi>;
  stashAplicar: (repositorioId: string, referencia: string, remover: boolean) => Promise<string>;
  stashDescartar: (repositorioId: string, referencia: string) => Promise<void>;
  remotosListar: (repositorioId: string) => Promise<RemotoGerenciarUi[]>;
  remotoAdicionar: (repositorioId: string, nome: string, url: string) => Promise<void>;
  remotoEditar: (repositorioId: string, nome: string, url: string) => Promise<void>;
  remotoRemover: (repositorioId: string, nome: string) => Promise<void>;
  gitignoreLer: (repositorioId: string) => Promise<EstadoGitignoreUi>;
  gitignoreSalvar: (repositorioId: string, conteudo: string) => Promise<void>;
  gitignoreAdicionar: (repositorioId: string, caminhoRelativo: string) => Promise<ResultadoAdicionarGitignore>;
  provedorLinks: (repositorioId: string, arquivoAtual?: string | null) => Promise<LinksProvedorUi>;
  provedorAbrirUrl: (url: string) => Promise<void>;
  repositorioApagar: (repositorioId: string, confirmacaoNome: string) => Promise<ResultadoApagarRepositorio>;
}

/** Implementação padrão do adaptador Git usando transporte IPC do Tauri. */
export const adaptadorGitTauri: AdaptadorGit = {
  verificarAmbiente: gitVerificarAmbiente,
  instalarSeAusente: gitInstalarSeAusente,
  listarRepositorios: gitListarRepositorios,
  salvarRepositorio: gitSalvarRepositorio,
  removerRepositorio: gitRemoverRepositorio,
  inspecionarPasta: gitInspecionarPasta,
  iniciarRepositorio: gitIniciarRepositorio,
  validarUrlRemoto: gitValidarUrlRemoto,
  clonarRepositorio: gitClonarRepositorio,
  conferirAcesso: gitConferirAcesso,
  statusUi: gitStatusUi,
  diffArquivoUi: gitDiffArquivoUi,
  preparar: gitPreparar,
  despreparar: gitDespreparar,
  descartar: gitDescartar,
  commitUi: gitCommitUi,
  pullUi: gitPullUi,
  pushUi: gitPushUi,
  syncAgora: gitSyncAgora,
  syncTextoConfirmacao: gitSyncTextoConfirmacao,
  syncValidarRemoto: gitSyncValidarRemoto,
  syncLigar: gitSyncLigar,
  syncDesligar: gitSyncDesligar,
  syncRetomar: gitSyncRetomar,
  syncRodadasListar: gitSyncRodadasListar,
  secretsDisponiveis: gitSecretsDisponiveis,
  logUi: gitLogUi,
  commitArquivosUi: gitCommitArquivosUi,
  reverterCommitUi: gitReverterCommitUi,
  diffCompletoUi: gitDiffCompletoUi,
  trecho: gitTrecho,
  branchesListar: gitBranchesListar,
  branchTrocar: gitBranchTrocar,
  branchCriar: gitBranchCriar,
  branchApagarLocal: gitBranchApagarLocal,
  branchCalcularPrRemota: gitBranchCalcularPrRemota,
  branchAbrirPrRemota: gitBranchAbrirPrRemota,
  stashesListar: gitStashesListar,
  stashAplicar: gitStashAplicar,
  stashDescartar: gitStashDescartar,
  remotosListar: gitRemotosListar,
  remotoAdicionar: gitRemotoAdicionar,
  remotoEditar: gitRemotoEditar,
  remotoRemover: gitRemotoRemover,
  gitignoreLer: gitGitignoreLer,
  gitignoreSalvar: gitGitignoreSalvar,
  gitignoreAdicionar: gitGitignoreAdicionar,
  provedorLinks: gitProvedorLinks,
  provedorAbrirUrl: gitProvedorAbrirUrl,
  repositorioApagar: gitRepositorioApagar,
};
