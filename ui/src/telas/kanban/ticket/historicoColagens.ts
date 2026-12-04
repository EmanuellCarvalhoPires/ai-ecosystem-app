// AIE-91: desfazer e refazer da colagem de imagens na descrição do ticket. O <textarea> não sabe
// desfazer o que o app insere por código (a imagem vira anexo no disco e a referência entra no
// texto), então cada colagem fica registrada aqui. Ctrl+Z remove a referência E o anexo criado
// por ela; Ctrl+Y recria os dois.

/** Um arquivo anexado por uma colagem: o conteúdo é guardado para poder refazer. */
export interface ItemColagem {
  arquivo: File;
  /** Caminho do anexo criado no ticket (muda se a colagem for refeita). */
  caminhoAnexo: string;
}

/** Uma colagem: o texto antes e depois dela e os anexos que ela criou. */
export interface ColagemImagem {
  textoAntes: string;
  textoDepois: string;
  /** Onde a referência entrou em `textoAntes`. */
  inicio: number;
  fim: number;
  itens: ItemColagem[];
}

/** Pilhas de desfazer e refazer das colagens de uma edição da descrição. */
export class HistoricoColagens {
  private desfazer: ColagemImagem[] = [];
  private refazer: ColagemImagem[] = [];

  /** Registra uma colagem nova; ela invalida o que havia para refazer. */
  registrar(colagem: ColagemImagem): void {
    this.desfazer.push(colagem);
    this.refazer = [];
  }

  /** Colagem a desfazer: só se ela foi a última edição, isto é, o texto ainda é o dela. */
  proximaParaDesfazer(textoAtual: string): ColagemImagem | null {
    const topo = this.desfazer[this.desfazer.length - 1];
    return topo && topo.textoDepois === textoAtual ? topo : null;
  }

  /** Colagem a refazer: só se o texto voltou ao de antes dela. */
  proximaParaRefazer(textoAtual: string): ColagemImagem | null {
    const topo = this.refazer[this.refazer.length - 1];
    return topo && topo.textoAntes === textoAtual ? topo : null;
  }

  /** Marca a colagem do topo como desfeita (passa para a pilha de refazer). */
  confirmarDesfeita(): void {
    const colagem = this.desfazer.pop();
    if (colagem) this.refazer.push(colagem);
  }

  /** Marca a colagem do topo como refeita, já com os anexos e o texto novos. */
  confirmarRefeita(colagem: ColagemImagem): void {
    this.refazer.pop();
    this.desfazer.push(colagem);
  }

  /** Esquece tudo (edição encerrada ou outro ticket). */
  limpar(): void {
    this.desfazer = [];
    this.refazer = [];
  }

  get tamanhoDesfazer(): number {
    return this.desfazer.length;
  }

  get tamanhoRefazer(): number {
    return this.refazer.length;
  }
}

/** Indica se a tecla é o desfazer (Ctrl/Cmd+Z), ou o refazer (Ctrl+Y, Ctrl/Cmd+Shift+Z). */
export function acaoDeHistorico(
  e: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">,
): "desfazer" | "refazer" | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  const tecla = e.key.toLowerCase();
  if (tecla === "z") return e.shiftKey ? "refazer" : "desfazer";
  if (tecla === "y" && !e.shiftKey) return "refazer";
  return null;
}
