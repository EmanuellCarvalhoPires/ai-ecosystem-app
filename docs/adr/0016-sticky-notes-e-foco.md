# ADR 0016: Sticky Notes e Foco

Data: 26/11/2026. Ticket: AIE-14. Situação: aceita.

## Contexto

Módulo novo "Sticky Notes e Foco": notas adesivas em Markdown no cofre, destacáveis em janelas flutuantes, e um widget de Foco que mostra uma tarefa por vez com timer. As telas aprovadas estão no artefato de design (cópia em `Cofre/Projetos/AI Ecosystem - App/Design/Protótipos/2026-11-26 - Sticky Notes e Foco/index.html`, decisões em `decisoes.md`); o HTML e o CSS aprovados são a especificação visual. Componentes no Design System: StickyNote, ColorSwatch, FloatingWindow, FocusWidget, TaskQueue, Switch.

## Decisão

### Onde fica cada coisa

- `crates/sticky` (`ai-ecosystem-sticky`): domínio sem Tauri, testável com `cargo test`: leitura e gravação das notas adesivas e do `Fila de Foco.md`, estado do timer e estado local das janelas (`sticky-notes.json`).
- `crates/core/src/config.rs`: `ConfigSticky` dentro de `Config` (campo `sticky`, `#[serde(default)]`).
- `src-tauri/src/sticky_notes.rs`: comandos, janelas flutuantes (`WebviewWindow`), laço do timer, notificação do Windows, itens da bandeja; registrado em `lib.rs`.
- `ui/src/telas/sticky-notes/`: módulo na janela principal (mural, nota aberta, Fila de Foco) e a seção de Configurações; `apiSticky.ts` é o cliente dos comandos.
- `ui/src/janelas/`: entrada leve das janelas flutuantes (`?janela=sticky&id=<id>` e `?janela=foco`), reaproveitando `ui/src/tema`.
- Estilos: `ui/src/estilos/sticky-notes.css` (módulo) e `ui/src/estilos/janelas-flutuantes.css` (janelas).

### Arquivos no cofre (pasta `ConfigSticky.pasta`, padrão `Sticky Notes`)

Nota adesiva, um `.md` por nota, nome do arquivo = título saneado (único; sufixo ` 2`, ` 3` se repetir). O `id` da nota é o nome do arquivo sem `.md`.

```markdown
---
tipo: sticky-note
cor: 4
arquivada: false
criada_em: 2026-11-26T10:12:00-03:00
atualizada_em: 2026-11-26T10:42:13-03:00
---
Checklist da release rel-2026.11.3

- [x] Conferir o pipeline #188 na develop
- [ ] Atualizar o changelog
```

- `cor`: 0 (padrão) a 6 (`canvas-1` a `canvas-6`). O título exibido é a primeira linha não vazia do corpo, sem `#`; nota vazia: "Nota sem título". Renomear o arquivo quando o título muda não é obrigatório na V1.
- Gravação pelo caminho seguro de `crates/notas` (ou `pastas::gravar_atomico`), preservando chaves de frontmatter desconhecidas.
- Concorrência: `sticky_salvar` recebe `versao_esperada` (o `atualizada_em` lido); se o arquivo mudou no disco, devolve erro com o prefixo `conflito:` e não grava.
- Excluir: move para a lixeira do app (`crates/notas` `arquivos`), nunca apaga de vez.

Fila de Foco, arquivo `Fila de Foco.md` na mesma pasta:

```markdown
---
tipo: fila-de-foco
---
# Fila de Foco

## Pendentes

- [ ] Revisar o PR do Clonador (DEVAT-52) <!-- timer:60m -->
- [ ] Reunião de alinhamento <!-- timer:30m horario:15:30 -->
- [ ] Ligar para o fornecedor <!-- horario:17:00 -->
- [ ] Organizar a pasta Anexos do cofre

## Concluídas

- [x] Conferir pipeline #188 · 26/11/2026 09:41 · 22 min <!-- concluida:2026-11-26T09:41:00-03:00 gasto:22m timer:30m -->
```

- A primeira pendente é a tarefa atual. Sem timer nem horário: sem o comentário.
- Horário opcional da tarefa: token `horario:HH:MM` no mesmo comentário do `timer:` (ordem de gravação: `timer`, depois `horario`; a leitura aceita qualquer ordem e linhas antigas só com `timer:`). `HH:MM` é o relógio local em 24 h, dois dígitos cada, de 00:00 a 23:59; fora disso o comando devolve `Invalido`. Na leitura, um `horario:` malformado é ignorado (se não houver `timer:` válido junto, o comentário inteiro continua como texto do título). O horário não vai para as concluídas.
- Operações por índice com `titulo_esperado`: se o título no índice não bate (o arquivo mudou fora do app), erro `conflito:` e nada é gravado.
- Pular: a tarefa atual vai para o fim das pendentes.
- Concluir: sai das pendentes e entra no topo das concluídas com data/hora local, tempo gasto (minutos, arredondado para cima, mínimo 1) e o timer configurado.
- Linhas que não seguem o formato são preservadas (o parser não perde texto do usuário).

### Estado local (fora do cofre)

`%APPDATA%\AI Ecosystem\sticky-notes.json`, sempre por `pastas::gravar_atomico`:

```json
{
  "versao": 1,
  "janelas": [
    { "rotulo": "sticky-checklist-da-release", "tipo": "nota", "nota_id": "Checklist da release rel-2026.11.3",
      "x": 1520, "y": 80, "largura": 300, "altura": 320, "monitor": "\\\\.\\DISPLAY1",
      "aberta": true, "fixada": true, "protegida": true, "bolinha": false }
  ],
  "timer": { "titulo": "Revisar o PR do Clonador (DEVAT-52)", "duracao_seg": 3600, "acumulado_seg": 1308, "iniciado_em_ms": 1795697000000, "esgotado_avisado": false },
  "horarios_avisados": { "data": "2026-11-26", "chaves": ["15:30|Reunião de alinhamento"] }
}
```

- Ao restaurar, se o monitor salvo não existe mais, ou a janela não tem folga visível em nenhum monitor atual (`FOLGA_VISIVEL`: pelo menos 48 px, ou ela inteira se for menor, dentro de algum monitor, em cada eixo; vale a área útil, sem a barra de tarefas), ela vai para o canto inferior direito do monitor principal (`janelas::posicao_restaurada`). Antes valia só o centro estar na tela: uma janela com o centro dentro e quase tudo fora passava.
- A bolinha gravada nunca fica parcialmente fora da área útil: `aplicar_medidas` passa a posição por `janelas::bolinha_dentro` (inteira dentro do monitor em que está; se nenhum pedaço toca um monitor atual, canto do principal), e `janelas::posicao_segura` faz o mesmo ao restaurar. Reduzir o card à bolinha usa `janelas::reduzir_para_bolinha` (canto inferior direito do card, preso à área útil do monitor do card), e voltar do card cresce/encolhe também passa por `bolinha_dentro`.
- Janela que já existe e ficou fora da tela (monitor desligado, posição antiga, erro de cálculo) é resgatada ao ser aberta pela bandeja, pela Fila ou na inicialização (`resgatar_se_fora`: compara a posição real do Windows, depois de criada, com os monitores atuais). Falhas de `set_position`, `show`, `unminimize` e `set_focus` são registradas em stderr, não engolidas.
- Timer: tempo restante = `duracao_seg - (acumulado_seg + agora - iniciado_em)`; `iniciado_em_ms` nulo = pausado. Negativo = tempo esgotado (o widget mostra `+mm:ss`).

### Configuração (`Config.sticky`)

```rust
pub struct ConfigSticky {
    pub pasta: String,                    // "Sticky Notes"
    pub fixar_padrao: bool,               // true
    pub protecao_padrao: bool,            // true
    pub restaurar_janelas: bool,          // true
    pub abrir_foco_ao_iniciar: bool,      // true (`#[serde(default)]` verdadeiro: config antiga, sem o campo, abre o Foco)
    pub duracao_padrao_min: Option<u32>,  // None
    pub som_ao_zerar: bool,               // false
    pub notificacao_ao_zerar: bool,       // true
    pub texto_notificacao: String,        // "Tempo esgotado: {tarefa} ({duracao})"
}
```

### Comandos (Tauri; argumentos em camelCase no `invoke`, snake_case no Rust)

| Comando | Argumentos | Devolve |
| --- | --- | --- |
| `sticky_listar` | — | `NotaAdesiva[]` (inclui arquivadas) |
| `sticky_criar` | `cor?` | `NotaAdesiva` |
| `sticky_salvar` | `id`, `corpo`, `versaoEsperada?` | `NotaAdesiva` |
| `sticky_definir_cor` | `id`, `cor` | `NotaAdesiva` |
| `sticky_arquivar` | `id`, `arquivada` | `NotaAdesiva` |
| `sticky_excluir` | `id` | — |
| `foco_ler` | — | `EstadoFoco` |
| `foco_adicionar` | `titulo`, `duracaoMin?`, `horario?` (`HH:MM`) | `EstadoFoco` |
| `foco_editar` | `indice`, `tituloEsperado`, `titulo`, `duracaoMin?`, `horario?` (ausente remove o horário) | `EstadoFoco` |
| `foco_remover` | `indice`, `tituloEsperado` | `EstadoFoco` |
| `foco_mover` | `de`, `para`, `tituloEsperado` | `EstadoFoco` |
| `foco_pular` | `tituloEsperado` | `EstadoFoco` |
| `foco_concluir` | `tituloEsperado` | `EstadoFoco` (o tempo gasto vem do timer) |
| `foco_timer` | `acao`: `iniciar` \| `pausar` \| `reiniciar` \| `estender` \| `definir`, `minutos?` | `EstadoFoco` |
| `sticky_config_ler` / `sticky_config_salvar` | — / `config` | `ConfigSticky` |
| `janela_nota_abrir` | `notaId` | `EstadoJanela` (traz para frente se já aberta) |
| `janela_foco_abrir` | — | `EstadoJanela` |
| `janela_flutuante_fechar` | `rotulo` | — |
| `janela_flutuante_fixar` | `rotulo`, `fixada` | `EstadoJanela` |
| `janela_flutuante_proteger` | `rotulo`, `protegida` | `EstadoJanela` (`protecao_suportada` diz se o Windows aplicou) |
| `janela_flutuante_bolinha` | `rotulo`, `bolinha` | `EstadoJanela` |
| `janela_flutuante_tamanho` | `rotulo`, `largura`, `altura`, `ancora` (`"cima-direita"` \| `"baixo-direita"`) | — (para o card da bolinha crescer a partir dela; a interface usa `"cima-direita"`) |
| `janelas_flutuantes_listar` | — | `EstadoJanela[]` |
| `janelas_notas_mostrar` | `visiveis` | — (bandeja: mostrar/ocultar as notas) |

`EstadoFoco = { fila: { pendentes: TarefaFoco[], concluidas: TarefaConcluida[] }, timer: EstadoTimer | null, agora_ms }`; `TarefaFoco = { titulo, duracao_min: number | null, horario: string | null }` (`horario` em `HH:MM`, `null` sem horário).

### Eventos (emitidos para todas as janelas)

- `sticky-mudou`: `{ nota: NotaAdesiva } | { excluida: string }`.
- `foco-mudou`: `EstadoFoco`.
- `foco-tempo-esgotado`: `{ titulo }` (uma vez por timer; o backend mostra a notificação do Windows se `notificacao_ao_zerar`, sem tirar o foco).
- `foco-horario-chegou`: `{ titulo, indice }` (índice nas pendentes). Um laço do backend confere a cada virada de minuto se o relógio local chegou ao horário de alguma tarefa PENDENTE (qualquer posição da fila) e avisa uma vez por tarefa por dia; o backend também mostra a notificação do Windows "Chegou a hora" com o título da tarefa, sem tirar o foco, se `notificacao_ao_zerar`. Regras: na inicialização (primeira verificação que dá certo) os horários que já passaram hoje não avisam; tarefa nova ou editada com horário que já passou também não; mudar o horário rearma o aviso e concluir, remover ou virar o dia descartam as marcas. Quem já foi avisado fica em `sticky-notes.json` (`horarios_avisados`), então reiniciar o app não repete.
- `janelas-flutuantes-mudou`: `EstadoJanela[]`.
- Já existentes e reaproveitados: `aparencia-mudou` (tema ao vivo nas janelas flutuantes), `cofre-mudou` (edição fora do app: recarregar), `salvar-antes-de-sair` (as janelas flutuantes gravam o que está pendente).

### Janelas flutuantes

- Rótulos: `foco` e `sticky-<slug do id>`; URL `index.html?janela=foco` e `index.html?janela=sticky&id=<id codificado>`.
- `decorations: false`, `transparent: true` (para a bolinha), `skip_taskbar: true`, `always_on_top` conforme `fixada`, `set_content_protected(protegida)`, sem roubar o foco ao abrir pela bandeja (`focused: false` quando aberta automaticamente).
- Proteção de captura: `WDA_EXCLUDEFROMCAPTURE` exige Windows 10 2004 (build 19041); abaixo disso a janela abre normalmente, `protecao_suportada: false` e a interface mostra o aviso.
- Fechar a janela principal (bandeja) não fecha as flutuantes; "Sair" fecha tudo depois do `salvar-antes-de-sair`.
- Capabilities próprias em `src-tauri/capabilities/flutuantes.json` (janelas `foco` e `sticky-*`).
- Abrir o Foco ao iniciar: com `abrir_foco_ao_iniciar` (padrão ligado, Configurações > Sticky Notes e Foco), o app abre a janela `foco` ao subir mesmo que na última sessão estivesse fechada (`janelas::janelas_para_iniciar`, decisão pura e testada: as janelas abertas se `restaurar_janelas`, mais o Foco se faltar na lista, sem duplicar). Usa o estado salvo (posição restaurada com as salvaguardas acima, bolinha e fixada), abre com `focar = false` (não rouba o foco do app) e, se a janela já existe, só a mostra. Desligada, a inicialização restaura somente as janelas que estavam abertas. Fechar o widget com o app aberto continua valendo até a próxima inicialização.
- Bolinha: a PÍLULA (proposta C do artefato de design; substituiu o orbe redondo). Janela de 180×56 lógicos (`TAMANHO_BOLINHA` em `crates/sticky/src/janelas.rs`, espelhada em `LARGURA_BOLINHA`/`ALTURA_BOLINHA`/`MARGEM_BOLINHA` de `ui/src/janelas/geometriaFoco.ts`; os testes `contrato_do_tamanho_da_bolinha` (Rust) e `geometriaFoco.test.ts` (UI) leem a fonte do outro lado e falham se divergirem): pílula de 172×48 com 4 px de margem, largura fixa em todos os estados (a janela não redimensiona ao trocar de estado). No hover a interface pede `janela_flutuante_tamanho` para o tamanho do card com `ancora: "cima-direita"` (canto superior direito fixo: o card cresce para baixo e para a esquerda) e volta ao sair (atrasos 280 ms / 400 ms; a pílula só mostra o círculo em repouso e, com o mouse por cima, expande para a esquerda em 200 ms antes de o card abrir). Se o card não couber na área útil do monitor (passaria da borda inferior ou esquerda), a janela é deslocada o mínimo necessário (`janelas::ancorar_cima_direita_cabendo`); a posição da bolinha antes do crescimento fica guardada na memória e é restaurada exatamente ao voltar ao tamanho dela. A posição persistida é sempre a da bolinha (canto superior esquerdo da janela de 180×56), e sem a posição guardada (corrida entre a gravação e a volta do card) vale o canto superior direito da janela, a âncora que a interface usa. `"baixo-direita"` continua aceita (canto inferior direito fixo; guarda a posição da bolinha do mesmo jeito). Em qualquer volta à bolinha a posição passa por `bolinha_dentro`. As funções puras de geometria da bolinha (`bolinha_dentro`, `reduzir_para_bolinha`, `ancorar_cima_direita_cabendo`, `alvo_cima_direita`, `bolinha_valida`, `gravar_posicao`) trabalham com largura E altura, não mais com um lado.
- Migração do orbe (56×56) para a pílula: o `sticky-notes.json` já existente pode ter a janela `foco` com `bolinha: true` e `largura/altura: 56`. Ao restaurar uma janela em modo bolinha (`abrir_ou_focar` → `janelas::bolinha_restaurada`), vale SEMPRE o tamanho atual da pílula, não o gravado: o canto superior direito do que estava gravado fica onde estava (a pílula cresce para a esquerda de onde a bolinha estava) e o resultado passa por `posicao_segura` (inteiro dentro da área útil do monitor; monitor gravado que sumiu ou posição fora de qualquer monitor: canto do principal). A conta usa pixels físicos (escala do monitor), é idempotente e o estado novo (tamanho e posição) é gravado já na abertura da janela. Não há edição manual do JSON; a migração é só no código (testes `bolinha_antiga_de_56_px_migra_para_a_pilula_*`, `migracao_*` e `restaurar_*` em `janelas.rs` e `sticky_notes.rs`).

#### A pílula (visual e movimento)

- Superfície `--surface`, borda `--border`, `--radius-pill`, sombra `--shadow-sm`. À esquerda, mini anel de progresso de 36 px com traço de 4 px (trilha `--border`, arco `--accent`, pontas arredondadas, começa no topo, sentido horário, mostra o tempo GASTO, como a barra do card) e um glifo Lucide dentro (traço 1,75): Check em andamento, Pause pausado, CircleAlert esgotado, Play tarefa pronta para iniciar, Plus sem tarefa. À direita, duas linhas: título forte (15 px, peso 700: "38 min", "<1 min" com menos de um minuto, "Pausado", "Esgotou", "Adicionar", "Concluída") e subtítulo discreto em `--text-muted` (11 px, peso 500: nome da tarefa atual, truncado com reticências; "nova tarefa" sem tarefa).
- Estados (`EstadoPilula` em `ui/src/janelas/widgetLogica.ts`, `visaoPilula`: função pura testada que devolve título, subtítulo, glifo, fração do anel, estado, `urgente`, rótulo e dica): `andamento` (anel `--accent`); `pausado`, `parado` e `sem-timer` (anel e glifo em `--text-muted`, sem sombra de destaque); `esgotado` (contorno, anel e título em `--warning`, halo discreto); `vazio` (círculo `--accent-soft` com Plus, sem anel, borda normal); `concluindo` (instante da conclusão).
- Micro-interações, todas só em CSS com `--dur-*` e `--curva` e desligadas com `prefers-reduced-motion`: hover levanta 1 px e a sombra cresce; o card abre com origem no canto superior direito, sem salto; o anel avança com transição suave a cada tique de 1 s; ao concluir a tarefa o anel completa e o check dá um "pop" (1 → 1,18 → 1, ~280 ms) por `CONCLUSAO_PILULA_MS` antes de a pílula mostrar a próxima tarefa (`useVisaoPilula`, só quando a tarefa que saiu do topo foi concluída, não pulada nem removida); no tempo esgotado o contorno respira 2 vezes e para; com menos de 1 minuto o título pulsa de leve uma vez por minuto; clique dá o feedback de pressionar (escala 0,98).
- Código: `ui/src/janelas/PilulaFoco.tsx` (apresentação e `useVisaoPilula`), estilos `.wf-pilula*` em `ui/src/estilos/janelas-flutuantes.css`. O orbe de vidro, a ondulação do clique e a respiração do brilho foram removidos.

### Defeito corrigido: widget fora da tela (26/11/2026)

(Os números dos dois defeitos abaixo são da época do orbe de 56×56; as regras valem para a pílula de 180×56 com largura e altura.)

Sintoma: o widget de Foco "não abria". O `sticky-notes.json` tinha a bolinha em x=1937 (largura 56) numa tela de 1920 px, e a janela existia, visível, 17 px além da borda direita. Causa (reproduzida em teste de unidade com esses números): `janela_flutuante_bolinha(true)` calculava a bolinha como o canto inferior direito da janela normal sem conferir o monitor, e a janela normal pode ser arrastada para a borda com só o centro dentro da tela (card de 320 px em x=1673 tem a borda direita em 1993; a bolinha sai em 1673+320-56 = 1937). A restauração só olhava o centro e abrir pela bandeja ou pela Fila não resgatava uma janela já existente. Correção e testes: `crates/sticky/src/janelas.rs` e `src-tauri/src/sticky_notes.rs` (regras na seção "Estado local").

### Defeito corrigido: bolinha saltando ~270 px com o card (26/11/2026)

Sintoma (vídeo do usuário): com a bolinha perto do canto superior direito, ela saltava ~270 px para a direita, ficava cortada pela borda e, ao sair, voltava. Causas (todas no vídeo, quadro a quadro, e reproduzidas em teste):

1. **Posição guardada velha.** `BOLINHA_ANTES_DE_CRESCER` guardava só onde a bolinha estava antes de o card crescer. Se o usuário agarrava o orbe com o card aberto e arrastava, ao fechar o card a bolinha voltava à posição guardada (o salto de volta). Agora a lembrança é `Crescimento { original, crescida }` e só vale enquanto a janela continua em `crescida` (`bolinha_valida`); movida pelo usuário, a bolinha é o canto superior direito da janela, onde ele a vê. Vale também para a posição gravada (`gravar_posicao`) e para crescer de novo.
2. **Arraste brigando com o encolhimento.** O arraste nativo começava com a janela ainda do tamanho do card e o encolhimento (`janela_flutuante_tamanho` 56x56) chegava no meio do arraste, deslocando a janela contra o Windows, que a repunha sob o cursor a cada movimento (o orbe, colado no canto direito do card, ia 272 px para o lado). A interface agora volta a janela aos 56 px e só então chama `startDragging` (`ui/src/janelas/arrasteBolinha.ts`, sem arraste se o botão já foi solto), e o comando não faz nada quando a janela já tem o tamanho pedido (`alvo_cima_direita` devolve `None`).
3. **Duas chamadas ao Windows.** Mudar posição e tamanho em dois `set_*` assíncronos deixava a janela por um instante grande no lugar da bolinha (ou pequena no lugar do card), com o orbe 272 px fora do ponto. Agora `aplicar_geometria` usa um único `SetWindowPos` síncrono (posição, largura e altura), e `GEOMETRIA` serializa os comandos de tamanho e de bolinha (os comandos async rodavam em paralelo).

Testes: `regressao_*` em `src-tauri/src/sticky_notes.rs` e `arrasteBolinha.test.ts`.

## Consequências

- O Vault Search indexa a pasta `Sticky Notes/` sem mudança, por estar no cofre.
- O estado de janelas e timer não vai para o cofre nem para o Obsidian Sync.
- Fora de escopo na V1: Jira, Kanban, macOS e Linux.
- Tools MCP do módulo (AIE-47): ver `docs/adr/0017-tools-mcp-sticky-e-foco.md`.
