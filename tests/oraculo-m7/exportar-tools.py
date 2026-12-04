"""Exporta schemas de tools de um banco tools.db para JSON compatível com ToolCatalogo."""

import json
import sqlite3
import sys
from pathlib import Path


def analisar_schema(bruto: str | None) -> object | None:
    if not bruto or not bruto.strip():
        return None
    try:
        return json.loads(bruto)
    except json.JSONDecodeError:
        return None


def main(argv: list[str]) -> int:
    if len(argv) != 4:
        print(
            "Uso: python exportar-tools.py <module_id> <banco.db> <saida.json>",
            file=sys.stderr,
        )
        return 2

    module_id, caminho_banco, caminho_saida = argv[1], argv[2], argv[3]
    banco_uri = f"{Path(caminho_banco).resolve().as_uri()}?mode=ro"

    conexao = sqlite3.connect(banco_uri, uri=True)
    try:
        cursor = conexao.execute(
            """
            SELECT name, module_id, title, resumo, description, categoria, efeito, exposicao, kind, input_schema
            FROM tools
            WHERE module_id = ? AND kind = 'tool'
            ORDER BY name
            """,
            (module_id,),
        )
        itens = []
        for (
            name,
            mod_id,
            title,
            resumo,
            description,
            categoria,
            efeito,
            exposicao,
            kind,
            input_schema,
        ) in cursor.fetchall():
            itens.append(
                {
                    "id": name,
                    "modulo": mod_id,
                    "titulo": title if title is not None else None,
                    "resumo": resumo or "",
                    "descricao": description or "",
                    "categoria": categoria or "",
                    "efeito": efeito or "",
                    "exposicao": exposicao or "",
                    "kind": kind or "tool",
                    "schema": analisar_schema(input_schema),
                }
            )
    finally:
        conexao.close()

    saida = Path(caminho_saida)
    saida.parent.mkdir(parents=True, exist_ok=True)
    saida.write_text(
        json.dumps(itens, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    print(f"Exportadas {len(itens)} tools do módulo '{module_id}' para {saida}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
