# ADR 0003 - Cofre de segredos (Environment Keys)

Data: 13/11/2026. Marco: M3.

## Contexto

No Obsidian, o plugin Environment Keys guarda credenciais, Values e pacotes de API em um cofre próprio (`vault.enc`) protegido pela senha do plugin, além de oferecer tools HTTP e de execução de API com regras por host e aprovação. O app AI Ecosystem precisa trazer essas capacidades para fora do Obsidian com uma única senha para o usuário, sem exigir uma segunda senha ao destravar o app, sem vazar valores secretos para fora do cofre e sem alterar o `vault.enc` original do plugin durante a migração.

## Decisão

- **Formato próprio `segredos.enc` com DEK**: os dados do módulo de segredos ficam na pasta de dados do app em `segredos.enc`, cifrados por uma chave de dados (DEK) aleatória. A DEK é envolvida duas vezes: pela chave derivada da senha do app e por uma chave derivada do código de recuperação. Trocar a senha ou recuperar o acesso só reenvolve a DEK, mantendo o conteúdo do cofre intacto.
- **Uma senha só compartilhada com o app**: destravar o app deriva a chave a partir da senha e do sal de `clientes.json` e abre tanto o porteiro quanto o cofre de segredos. Ao trocar a senha pelo app, o núcleo valida a senha atual, deriva a nova chave com o mesmo sal, chama `trocar_chave` nos módulos nativos (recifrando a DEK de `segredos.enc`), recifra os tokens em `clientes.json` e grava o novo hash em `config.json`.
- **Código de recuperação mostrado uma única vez**: ao criar `segredos.enc` pela primeira vez (ou quando o usuário gera um novo código), o código de recuperação fica pendente em memória para exibição única pela interface (`codigo_recuperacao_pendente` limpa após a leitura).
- **Importação única do `vault.enc` do plugin sem alterá-lo**: o usuário pode importar segredos, Values e configurações do plugin informando a senha do plugin uma vez; o importador lê o `vault.enc` existente na pasta do cofre em modo somente leitura, sem modificá-lo nem apagá-lo.
- **Modo sombra só em leitura**: chamadas encaminhadas ao modo sombra para o módulo de segredos restringem-se a operações de leitura, evitando efeitos colaterais duplicados e mantendo os valores secretos fora do log de diferenças do Inspector.
- **Posse assumida das tools de API**: o app passa a responder diretamente pelas tools HTTP e de API (`http_request`, pacotes, instâncias e Values) quando a rota está no serviço, além de permitir que agentes peçam a criação de um segredo pela interface sem enviar ou receber o valor secreto (evento `"segredo-pedido"` e janela modal de preenchimento pelo usuário).

## Consequências

- **Tokens do plugin descartados na recuperação pelo código**: na recuperação com o app travado, a senha antiga não é conhecida, então não é possível decifrar os tokens do plugin guardados em `clientes.json`. Esses tokens do plugin são descartados (`descartar_tokens_plugin`) e o usuário reconfigura se ainda usar o plugin em rota antiga; os tokens próprios emitidos pelo app continuam válidos.
- **Convivência sem conflito com o plugin**: o plugin continua com o `vault.enc` dele intacto até ser desligado ou removido pelo usuário.
- **Troca de senha exige recifra atômica**: se `trocar_chave` falhar em qualquer módulo nativo, `clientes.json` e `config.json` não são atualizados.
