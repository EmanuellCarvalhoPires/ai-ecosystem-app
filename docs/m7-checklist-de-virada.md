# Checklist de virada — AI Kanban e AI Templates (M7)

Siga esta ordem para colocar o **AI Kanban** (`ai-kanban`) e o **AI Templates** (`ai-templates`) nativos do app em uso com segurança:

1. **Conferir o app destravado e a tela Configurações:**
   - Abra e destrave o AI Ecosystem 2.0.
   - Entre em **Configurações** e confirme que as seções de **Kanban** e **Moldes** aparecem com a situação carregada e sem erro.

2. **Trocar as rotas para `sombra`:**
   - Em **Configurações**, mude a rota do módulo `ai-kanban` para **Sombra**.
   - Mude também a rota do módulo `ai-templates` para **Sombra**.

3. **Usar normalmente por uma semana:**
   - Trabalhe no dia a dia durante uma semana mantendo os dois módulos em **Sombra** (o plugin do Obsidian continua respondendo, e o app compara as tools de leitura em paralelo).

4. **Conferir as diferenças no Inspector:**
   - Abra o **Inspector** no app e verifique se houve qualquer diferença registrada entre o app e os plugins.
   - Observação: a tool `kanban_get_ticket` não entra nessa comparação automática da sombra porque gera novos IDs de checklist e comentário na leitura (sua equivalência já foi validada pelos oráculos).

5. **Virar para `servico`:**
   - Se após a semana de uso houver **zero diferenças** relevantes, troque a rota de `ai-kanban` e de `ai-templates` para **Serviço**.

6. **Testar um dia inteiro com o Obsidian fechado:**
   - Feche o Obsidian por um dia e use normalmente as tools de quadros, tickets e criação de notas por molde.

7. **Como voltar atrás, se precisar:**
   - Basta voltar a rota de `ai-kanban` e/ou `ai-templates` para **Plugin** em **Configurações**.

8. **O que NÃO fazer:**
   - **Não desligue os plugins AI Kanban e AI Templates dentro do Obsidian:** eles continuam ligados para manter as telas visuais no Obsidian.
   - **Não apague o arquivo `data.json` dos plugins** em `.obsidian/plugins/ai-kanban/` e `.obsidian/plugins/ai-templates/`: o app lê as configurações base diretamente de lá.
   - **Não edite o mesmo quadro ou ticket nos dois lados ao mesmo tempo sem atenção:** embora o app releia o arquivo antes de gravar para preservar alterações externas, editar a mesma linha ou coluna simultaneamente no app e no Obsidian pode causar conflito ou exigir cuidado extra.
