import type { RelatorioImportacao } from "../../api";

/** Caminho, dentro da pasta de notas, de onde o app lê o cofre do plugin. */
export const CAMINHO_VAULT_PLUGIN = ".obsidian/plugins/environment-variables/vault.enc";

/** Texto do resultado da importação. Lista só nomes ignorados, nunca valores. */
export function mensagemImportacaoPlugin(relatorio: RelatorioImportacao): string {
  const credenciais =
    relatorio.segredos_importados === 1
      ? "1 credencial"
      : `${relatorio.segredos_importados} credenciais`;
  const values =
    relatorio.valores_importados === 1 ? "1 value" : `${relatorio.valores_importados} values`;
  let texto = `Importação concluída: ${credenciais} e ${values}.`;
  if (relatorio.ignorados.length > 0) {
    texto += ` Já existiam e foram mantidos: ${relatorio.ignorados.join(", ")}.`;
  }
  return texto;
}
