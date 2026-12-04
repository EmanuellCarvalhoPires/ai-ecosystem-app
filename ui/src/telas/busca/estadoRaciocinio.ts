// Lógica pura do card "Raciocínio da IA local" (AIE-71): em que situação ele está, o texto e o
// custo de cada opção (tempo extra máximo a partir da velocidade medida) e o que as opções
// permitem escolher. O desenho aprovado está em Design/Pencil/AIE-71 Logs da IA local.pen.
import type { EstadoRaciocinio } from "./apiBusca";

/** Em que situação o card está. */
export type SituacaoRaciocinio =
  /** Medição feita e o modelo expõe o raciocínio: todas as opções valem. */
  | "pronto"
  /** Velocidade ainda não medida (primeiro acesso, ou outro modelo). */
  | "nao_medido"
  | "medindo"
  /** Sem placa de vídeo identificada: só Desligado. */
  | "sem_gpu"
  /** O modelo não devolve o texto do raciocínio: só Desligado. */
  | "nao_expoe"
  | "erro_teste";

export function situacaoDoRaciocinio(r: EstadoRaciocinio, medindo: boolean, erroTeste: string | null): SituacaoRaciocinio {
  if (!r.tem_gpu) return "sem_gpu";
  if (medindo || r.medindo) return "medindo";
  if (erroTeste !== null) return "erro_teste";
  if (r.medicao === null) return "nao_medido";
  return r.medicao.expoe_raciocinio ? "pronto" : "nao_expoe";
}

/** Só a opção Desligado vale. */
export function opcoesBloqueadas(situacao: SituacaoRaciocinio): boolean {
  return situacao === "sem_gpu" || situacao === "nao_expoe";
}

/** Valor sentinela de "raciocínio completo" (sem limite), espelhando `LIMITE_ILIMITADO` no Rust. */
export const LIMITE_ILIMITADO = 4294967295;
/** Maior limite finito antes de liberar o raciocínio completo. */
export const LIMITE_MAXIMO_FINITO = 6000;
/** Passo padrão do controle deslizante, em tokens. */
export const LIMITE_PASSO = 100;

/** Verdadeiro quando o valor representa raciocínio completo (sem limite). */
export function ehIlimitado(tokens: number): boolean {
  return tokens >= LIMITE_ILIMITADO;
}

/** Posição máxima do `<input type="range">` (um passo acima do maior limite finito = Completo). */
export function maximoDoSlider(r: EstadoRaciocinio): number {
  const max = r.maximo ?? LIMITE_MAXIMO_FINITO;
  const passo = r.passo ?? LIMITE_PASSO;
  return max + passo;
}

/** Converte o limite salvo (0, 100..6000 ou ilimitado) para a posição numérica do slider. */
export function tokensParaSlider(tokens: number, r: EstadoRaciocinio): number {
  const max = r.maximo ?? LIMITE_MAXIMO_FINITO;
  const passo = r.passo ?? LIMITE_PASSO;
  if (tokens <= 0) return 0;
  if (ehIlimitado(tokens)) return max + passo;
  return Math.min(max, Math.max(0, tokens));
}

/** Converte a posição numérica do slider para o limite enviado ao backend. */
export function sliderParaTokens(posicao: number, r: EstadoRaciocinio): number {
  const max = r.maximo ?? LIMITE_MAXIMO_FINITO;
  const ilimitado = r.ilimitado ?? LIMITE_ILIMITADO;
  if (posicao <= 0) return 0;
  if (posicao > max) return ilimitado;
  return Math.round(posicao);
}

/** Percentual (0 a 100) da posição atual do slider, para preencher a trilha e posicionar o balão. */
export function percentualSlider(posicao: number, maxSlider: number): number {
  if (maxSlider <= 0) return 0;
  return Math.min(100, Math.max(0, (posicao / maxSlider) * 100));
}

/** Texto curto mostrado dentro do balão acima do thumb do slider. */
export function textoBalao(tokens: number): string {
  if (tokens <= 0) return "Desligado";
  if (ehIlimitado(tokens)) return "Completo";
  return formatarTokens(tokens);
}

/** "1.500" (separador de milhar em português). */
export function formatarTokens(n: number): string {
  return Math.round(n)
    .toString()
    .replace(/\B(?=(\d{3})+(?!\d))/g, ".");
}

/** "Desligado", "1.500 tokens por pergunta" ou "Raciocínio completo". */
export function tituloDoNivel(tokens: number): string {
  if (tokens <= 0) return "Desligado";
  if (ehIlimitado(tokens)) return "Raciocínio completo";
  return `${formatarTokens(tokens)} tokens por pergunta`;
}

/**
 * Tempo extra máximo como o card mostra: "+12 s", "+40 s", "+1 min 15 s", "+2 min 30 s". Abaixo de
 * 20 s corta os decimais; daí em diante arredonda para múltiplos de 5 s.
 */
export function formatarTempoExtra(segundos: number): string {
  const total = segundos < 20 ? Math.floor(segundos) : Math.round(segundos / 5) * 5;
  if (total < 60) return `+${total} s`;
  const min = Math.floor(total / 60);
  const resto = total % 60;
  return resto === 0 ? `+${min} min` : `+${min} min ${resto} s`;
}

/** Tempo extra máximo de um nível à velocidade medida, em segundos; `null` sem velocidade válida. */
export function custoMaximoSegundos(tokens: number, tokensPorSegundo: number | null): number | null {
  if (tokens <= 0 || ehIlimitado(tokens) || tokensPorSegundo === null || !Number.isFinite(tokensPorSegundo) || tokensPorSegundo <= 0) {
    return null;
  }
  return tokens / tokensPorSegundo;
}

/** Texto à direita do resumo do nível selecionado. */
export function textoCusto(situacao: SituacaoRaciocinio, tokens: number, tokensPorSegundo: number | null): string {
  if (tokens === 0) return "Sem espera extra";
  if (ehIlimitado(tokens)) {
    return situacao === "sem_gpu" || situacao === "nao_expoe" ? "indisponível" : "Sem limite";
  }
  switch (situacao) {
    case "pronto": {
      const s = custoMaximoSegundos(tokens, tokensPorSegundo);
      return s === null ? "sem estimativa" : `até ${formatarTempoExtra(s)}`;
    }
    case "nao_medido":
      return "não medido";
    case "medindo":
      return "medindo...";
    case "erro_teste":
      return "sem estimativa";
    case "sem_gpu":
    case "nao_expoe":
      return "indisponível";
  }
}

/** Descrição do valor escolhido no slider. */
export function descricaoDoNivel(tokens: number): string {
  if (tokens <= 0) return "A IA responde direto, sem raciocinar.";
  if (ehIlimitado(tokens)) {
    return "Libera o raciocínio completo, sem limitar o agente em nada. O modelo pensa o quanto precisar em cada etapa.";
  }
  if (tokens <= 900) return "Raciocínio curto, para perguntas simples.";
  if (tokens <= 2200) return "Equilibrado, bom para a maioria das perguntas.";
  if (tokens <= 4400) return "Mais cuidado em perguntas com várias etapas.";
  return "Raciocínio longo, para tarefas complexas.";
}

/** Opção marcada: o limite que vale de verdade (bloqueado, vale Desligado). */
export function nivelMarcado(r: EstadoRaciocinio): number {
  return r.limite_efetivo;
}

/** Texto do selo à direita do título do card. */
export function seloDoCard(situacao: SituacaoRaciocinio): string {
  switch (situacao) {
    case "pronto":
      return "Este modelo expõe o raciocínio";
    case "nao_medido":
      return "Velocidade ainda não medida";
    case "medindo":
      return "Medindo a velocidade";
    case "sem_gpu":
      return "Sem GPU identificada";
    case "nao_expoe":
      return "Este modelo não expõe raciocínio";
    case "erro_teste":
      return "Teste não concluído";
  }
}

/** Frase do aviso aberto abaixo das opções, ou `null` na situação normal. */
export function avisoDoCard(situacao: SituacaoRaciocinio, r: EstadoRaciocinio, erroTeste: string | null): string | null {
  switch (situacao) {
    case "nao_medido":
      return "Meça a velocidade do modelo para ver quanto tempo cada opção pode acrescentar a uma pergunta. O teste leva cerca de 10 segundos e só precisa ser feito uma vez.";
    case "medindo":
      return "Medindo a velocidade do modelo (cerca de 10 segundos). A IA fica ocupada durante o teste.";
    case "sem_gpu":
      return "Sem GPU identificada, só a opção Desligado está disponível. Raciocinar só no processador deixaria cada pergunta lenta demais: com poucos tokens por segundo, 1.500 tokens levariam minutos. Para liberar, ligue o motor com GPU (Vulkan) em Motor local.";
    case "nao_expoe":
      return `${r.modelo_nome ?? "O modelo"} não expõe o raciocínio, então liberar tokens só deixaria a IA mais lenta. O log guarda as justificativas curtas que o agente escreve a cada passo e mostra "Este modelo não expõe raciocínio". Trocou de modelo? Teste de novo.`;
    case "erro_teste":
      return `Não foi possível medir a velocidade: ${erroTeste ?? "o teste falhou"}`;
    case "pronto":
      return null;
  }
}

/** Rótulo do botão de ação do card, ou `null` quando não há ação. */
export function acaoDoCard(situacao: SituacaoRaciocinio): { rotulo: string; tipo: "medir" | "motor" } | null {
  switch (situacao) {
    case "nao_medido":
      return { rotulo: "Medir velocidade", tipo: "medir" };
    case "pronto":
      return { rotulo: "Medir de novo", tipo: "medir" };
    case "nao_expoe":
      return { rotulo: "Testar de novo", tipo: "medir" };
    case "erro_teste":
      return { rotulo: "Tentar de novo", tipo: "medir" };
    case "sem_gpu":
      return { rotulo: "Abrir Motor local", tipo: "motor" };
    case "medindo":
      return null;
  }
}

/** "Velocidade medida: 40 tokens por segundo, em 29/11/2026". */
export function textoVelocidadeMedida(r: EstadoRaciocinio): string | null {
  if (r.medicao === null) return null;
  const data = new Date(r.medicao.medido_em);
  const quando = Number.isNaN(data.getTime()) ? "" : `, em ${data.toLocaleDateString("pt-BR")}`;
  return `Velocidade medida: ${Math.round(r.medicao.tokens_por_segundo)} tokens por segundo${quando}`;
}

/** Aviso mostrado ao salvar uma opção. */
export function avisoAoSalvar(tokens: number): string {
  if (tokens === 0) return "Raciocínio desligado. Vale a partir da próxima pergunta.";
  if (ehIlimitado(tokens)) return "Raciocínio completo (sem limite) salvo. Vale a partir da próxima pergunta.";
  return `Raciocínio de ${tituloDoNivel(tokens)} salvo. Vale a partir da próxima pergunta.`;
}

/** Aviso mostrado quando o teste termina. */
export function avisoAoMedir(r: EstadoRaciocinio): string {
  if (r.medicao === null) return "Teste concluído.";
  const velocidade = `Velocidade medida: ${Math.round(r.medicao.tokens_por_segundo)} tokens por segundo.`;
  return r.medicao.expoe_raciocinio ? velocidade : `${velocidade} Este modelo não expõe raciocínio.`;
}
