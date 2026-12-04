"""Gera o ícone definitivo do AI Ecosystem (identidade Areia), 1024x1024 RGBA.

Marca: um núcleo claro ligado a três satélites (o "ecossistema") sobre o quadrado terracota
`--accent` do tema Areia, com o fundo areia `--bg` nos traços. Desenhada com PIL em 4x e reduzida
para suavizar as bordas.

Uso: python design/gerar_icone.py design/icone.png
Depois: npx tauri icon design/icone.png (reescreve src-tauri/icons).
"""
import math
import sys

from PIL import Image, ImageDraw

L = 1024
S = 4  # supersampling
TERRACOTA = (0x9C, 0x50, 0x30, 255)
AREIA = (0xFB, 0xF8, 0xF3, 255)
AREIA_SUAVE = (0xF3, 0xE2, 0xD6, 255)


def p(v):
    return v * S


def main(saida):
    img = Image.new("RGBA", (L * S, L * S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([0, 0, p(L) - 1, p(L) - 1], radius=p(224), fill=TERRACOTA)

    cx, cy = 512, 540
    raio_orbita = 270
    angulos = [-90, 30, 150]  # topo, inferior direito, inferior esquerdo
    nos = [(cx + raio_orbita * math.cos(math.radians(a)), cy + raio_orbita * math.sin(math.radians(a))) for a in angulos]

    # Anel de órbita discreto.
    d.ellipse(
        [p(cx - raio_orbita), p(cy - raio_orbita), p(cx + raio_orbita), p(cy + raio_orbita)],
        outline=AREIA_SUAVE,
        width=p(14),
    )
    # Ligações do núcleo aos satélites.
    for x, y in nos:
        d.line([p(cx), p(cy), p(x), p(y)], fill=AREIA, width=p(34))
    # Satélites e núcleo.
    for x, y in nos:
        d.ellipse([p(x - 84), p(y - 84), p(x + 84), p(y + 84)], fill=AREIA)
        d.ellipse([p(x - 34), p(y - 34), p(x + 34), p(y + 34)], fill=TERRACOTA)
    d.ellipse([p(cx - 128), p(cy - 128), p(cx + 128), p(cy + 128)], fill=AREIA)
    d.ellipse([p(cx - 54), p(cy - 54), p(cx + 54), p(cy + 54)], fill=TERRACOTA)

    img.resize((L, L), Image.LANCZOS).save(saida)


if __name__ == "__main__":
    main(sys.argv[1])
