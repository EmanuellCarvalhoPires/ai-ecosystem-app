// AIE-65: guarda a URL (blob) já decodificada das imagens da descrição do ticket, para que
// remontar o componente (o que o React faz a cada renderização da seção, se o componente for
// recriado) não leia o arquivo de novo nem mostre o "Carregando" de novo, trocando a altura da
// descrição e reposicionando tudo.

/** Quanto tempo uma URL sem uso continua guardada antes de ser liberada. */
export const VALIDADE_SEM_USO_MS = 60_000;

interface Entrada {
  promessa: Promise<string>;
  url: string | null;
  usos: number;
  timer: ReturnType<typeof setTimeout> | null;
}

const entradas = new Map<string, Entrada>();

/** Chave do cache: a mesma imagem de tickets diferentes pode ter caminho relativo diferente. */
export function chaveImagemDescricao(caminhoTicket: string, alvo: string): string {
  return `${caminhoTicket}\u0000${alvo}`;
}

/** URL já pronta no cache (ou `null`), para a primeira renderização sem "Carregando". */
export function urlImagemEmCache(chave: string): string | null {
  return entradas.get(chave)?.url ?? null;
}

function liberarEntrada(chave: string, entrada: Entrada): void {
  entradas.delete(chave);
  if (entrada.url) URL.revokeObjectURL(entrada.url);
}

export interface ConcessaoImagem {
  promessa: Promise<string>;
  /** Devolve o uso; a URL só é liberada depois de `VALIDADE_SEM_USO_MS` sem ninguém usando. */
  liberar: () => void;
}

/** Pede a URL de uma imagem; vários pedidos da mesma chave compartilham uma única leitura. */
export function adquirirImagemDescricao(
  chave: string,
  carregar: () => Promise<Blob>,
): ConcessaoImagem {
  let entrada = entradas.get(chave);
  if (!entrada) {
    const nova: Entrada = { promessa: Promise.resolve(""), url: null, usos: 0, timer: null };
    nova.promessa = carregar().then(
      (blob) => {
        nova.url = URL.createObjectURL(blob);
        if (entradas.get(chave) !== nova) {
          // Liberada enquanto carregava: ninguém mais precisa dela.
          URL.revokeObjectURL(nova.url);
          nova.url = null;
        }
        return nova.url ?? "";
      },
      (erro: unknown) => {
        if (entradas.get(chave) === nova) entradas.delete(chave);
        throw erro;
      },
    );
    entradas.set(chave, nova);
    entrada = nova;
  }

  const atual = entrada;
  if (atual.timer) {
    clearTimeout(atual.timer);
    atual.timer = null;
  }
  atual.usos += 1;

  let devolvida = false;
  return {
    promessa: atual.promessa,
    liberar: () => {
      if (devolvida) return;
      devolvida = true;
      atual.usos -= 1;
      if (atual.usos > 0 || atual.timer) return;
      atual.timer = setTimeout(() => {
        if (atual.usos <= 0) liberarEntrada(chave, atual);
      }, VALIDADE_SEM_USO_MS);
    },
  };
}

/** Só para testes: esvazia o cache e libera as URLs. */
export function limparCacheImagensDescricao(): void {
  for (const [chave, entrada] of entradas) {
    if (entrada.timer) clearTimeout(entrada.timer);
    liberarEntrada(chave, entrada);
  }
}
