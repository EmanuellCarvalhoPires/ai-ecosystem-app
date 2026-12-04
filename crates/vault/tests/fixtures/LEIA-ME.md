# Fixtures do plugin Environment Keys

Estes arquivos servem para testar a importação de cofres gerados pelo plugin `obsidian-environment-variables` (versões 1 e 2, com e sem recuperação) sem depender de segredos reais.

## Arquivos gerados
- `vault-v2.enc`: Cofre v2 sem bloco de recuperação (padrão atual do plugin).
- `vault-v2-recuperacao.enc`: Cofre v2 com bloco de recuperação.
- `vault-v1.enc`: Cofre v1 (formato legado do plugin).

## Credenciais de teste
- **Senha mestra de teste:** `senha-de-teste-plugin`
- **Código de recuperação de teste:** `83D7-CC18-9BCF-703C-5FE7-1B72-B511-12BE`
- **Iterações PBKDF2:** 1000

## Como regenerar
Para regenerar os arquivos usando o código TypeScript original do plugin:

```powershell
# 1. Gerar o bundle ESM do vaultFile.ts no diretório temporário
& "C:\Program Files\nodejs\npx.cmd" --prefix C:\Users\Pessoa\Documents\obsidian-environment-variables esbuild C:\Users\Pessoa\Documents\obsidian-environment-variables\src\crypto\vaultFile.ts --bundle --platform=node --format=esm --outfile="$env:TEMP\aie-vaultfile.mjs"

# 2. Executar o script gerador
node C:\Users\Pessoa\Documents\ai-ecosystem-app\crates\vault\tests\fixtures\gerar-vault-plugin.mjs "$env:TEMP\aie-vaultfile.mjs"
```
*(Nota: se um novo código de recuperação for gerado na regeneração, atualize este arquivo e o teste correspondente.)*
