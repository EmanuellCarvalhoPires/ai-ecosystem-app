# 0025 - Rascunho de e-mail no Outlook com variáveis do cofre

- Data: 01/12/2026
- Ticket: AIE-92
- Situação: aceita

## Contexto

O `fill_document` (AIE-83) gera documentos com dados do cofre e os entrega em `.7z` protegido, com a senha só na tela do app. Faltava o passo seguinte: a IA montar o e-mail que leva esse documento. As decisões vêm do Contexto e Regras do ticket e da entrevista de 01/12/2026.

## Decisões

### Tool nova, separada do `fill_document`

`create_email_draft` fica no módulo de segredos (`crates/vault/src/rascunho_email.rs`, definição em `tools.rs`, despacho em `servico.rs`) e em `EXPOSTAS_PADRAO`. O `fill_document` sempre grava `.7z` protegido; a nova tool só abre uma janela do Outlook, que fica fora do cofre. Vale no MCP e, pelo `tools_run`, nos três motores do chat da busca (IA local, Claude Code e Antigravity): a ação pausa para a aprovação da pessoa, com os argumentos exatos (só referências, nunca valores).

Parâmetros: `para`, `cc`, `cco` (texto com `;` ou `,` ou lista), `assunto`, `corpo`, `formato_corpo` (`html` padrão, `md` ou `txt`), `anexos` (caminhos absolutos) e `dry_run`. Assunto, destinatários e corpo aceitam `{{Grupo.campo}}` e `{{group:Grupo:campo}}`; a substituição acontece dentro do app.

### Recusas (nada abre)

Referência inválida, campo vazio, `{{...}}` sobrando (inclusive `{{secret:...}}`), campo do tipo token ou senha em qualquer parte do e-mail, endereço inválido, anexo inexistente ou anexo que seja credencial (`credenciais::eh_sensivel`, que passou da `crates/busca` para `crates/core` para o módulo de segredos usá-lo; a busca reexporta). Dado pessoal e demais campos substituem normalmente. As mensagens de erro nunca trazem valor, endereço, assunto, corpo nem caminho de anexo.

### Como o Outlook abre

`crates/documentos/src/email.rs`. Nunca envia e nunca salva em Rascunhos pelo app.

1. **COM (Outlook clássico):** um script do PowerShell (`-File`, só ASCII, sem janela) cria o item (`CreateItem`, `To`/`CC`/`BCC`, `HTMLBody`, `Attachments.Add`) e chama `Display()`. Os dados vão num JSON UTF-8 temporário que o script lê; nada passa pela linha de comando. Falha ou 90 s sem resposta cai no plano B.
2. **`.eml` (Outlook novo, que não aceita COM):** MIME com `X-Unsent: 1`, HTML em base64 e anexos lidos aos pedaços, aberto por `ShellExecuteW` (programa padrão de `.eml`).

Os temporários ficam em `<dados>\rascunhos-email`, com nome aleatório: JSON e script são apagados assim que o PowerShell termina; o `.eml` é apagado depois de 5 min por uma thread e, se o app fechar antes, pela limpeza de arquivos com mais de 1 h a cada novo rascunho.

### Zero-knowledge

A resposta da tool devolve só `ok`, `metodo` (`com` ou `eml`) e `chaves_usadas` (no `dry_run`: `ok`, `dry_run`, `chaves_usadas`, `total_referencias`). Valores e a senha do `.7z` nunca saem do app; o corpo montado só existe na memória (`Zeroizing`) e nos temporários acima.

## Conferência nesta máquina (01/12/2026)

- Outlook clássico (COM): abriu o rascunho com assunto acentuado, Para/Cc/Cco, anexo e corpo em HTML; ao fechar descartando, nada ficou em Rascunhos.
- Outlook novo (via `.eml`, que aqui está associado ao novo): abre como rascunho editável (botão Enviar, campos Para/Cc/Cco, assunto, anexo, corpo e assinatura). **O próprio Outlook novo salva o rascunho em Rascunhos** ("Rascunho salvo às ..."); o app não tem como impedir isso.

## Consequências

- `ai-ecosystem-documentos` ganhou `serde_json` e, no Windows, `windows` (`Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`).
- O destinatário só abre o `.7z` com a senha; entregá-la é com a pessoa (fora de escopo: envio automático, salvar em Rascunhos, entrega da senha).
- Exemplo manual: `cargo run -p ai-ecosystem-documentos --example rascunho_outlook -- <pasta> com|eml|auto` (use sempre destinatários fictícios e feche sem salvar).
