# Instalação do AI Ecosystem no Windows

Este guia mostra como instalar o **AI Ecosystem** pela primeira vez no Windows e o que fazer se o aviso do Windows Defender SmartScreen aparecer.

## 1. Baixar o instalador

1. Abra a página de [Releases do AI Ecosystem](https://github.com/EmanuellCarvalhoPires/ai-ecosystem-app/releases/latest).
2. Baixe o arquivo **`AI Ecosystem_<versão>_x64-setup.exe`**.

## 2. Permitir a execução no SmartScreen (apenas na primeira vez)

Por ser um projeto open-source sem certificado pago de assinatura de código da Microsoft, o Windows pode exibir a tela azul *"O Windows protegeu o computador"* na primeira instalação.

Para continuar em 2 cliques:

1. Na janela do SmartScreen, clique em **Mais informações**.
2. Clique no botão **Executar assim mesmo**.

Depois disso, o instalador abre normalmente e conclui a instalação em poucos segundos — sem precisar de permissão de administrador.

> **Atualizações futuras:** depois de instalado, você não precisa mais baixar instaladores manualmente. O próprio AI Ecosystem avisa no sino quando há uma versão nova, verifica a assinatura criptográfica do pacote e aplica a atualização em 1 clique.

## 3. Conferir a integridade do arquivo (opcional)

Toda release acompanha um arquivo `SHA256SUMS.txt`. Para conferir o instalador baixado no PowerShell:

```powershell
Get-FileHash ".\AI Ecosystem_0.2.0_x64-setup.exe" -Algorithm SHA256
```

Compare o código exibido com a linha correspondente em `SHA256SUMS.txt`.

---

## Para mantenedores: chaves de assinatura do auto-update

O auto-update do Tauri (`tauri-plugin-updater`) usa um par de chaves Minisign para garantir que nenhum pacote adulterado seja instalado.

### Gerar o par de chaves (uma única vez)

```powershell
npx tauri signer generate -w "$env:USERPROFILE\.tauri\ai-ecosystem.key"
```

- Defina uma senha forte para a chave privada e guarde o arquivo `.key` e a senha em um gerenciador de senhas (nunca coloque a chave privada no repositório).
- O comando gera também `ai-ecosystem.key.pub` (chave pública).

### Configurar no repositório

1. Copie o conteúdo de `ai-ecosystem.key.pub` para `plugins.updater.pubkey` em `src-tauri/tauri.conf.json`.
2. No GitHub (`Settings → Secrets and variables → Actions`), cadastre dois segredos:
   - `TAURI_SIGNING_PRIVATE_KEY`: conteúdo integral de `ai-ecosystem.key`.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: a senha definida ao gerar a chave.

### Rotação de chaves

Se precisar trocar o par de chaves:

1. Gere um novo par de chaves em um novo caminho.
2. Publique uma versão intermediária contendo a nova `pubkey` em `src-tauri/tauri.conf.json`, ainda assinada com a chave antiga (para que os usuários já instalados aceitem o upgrade).
3. Após os usuários migrarem para a versão intermediária, atualize os segredos `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` no GitHub Actions para a chave nova.
