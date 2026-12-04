"""Gera o ícone provisório do app (cadeado claro sobre quadrado terracota), 1024x1024 RGBA.

Uso: python gerar_icone_provisorio.py <saida.png>. Só usa a biblioteca padrão.
"""
import struct
import sys
import zlib

L = 1024
FUNDO = (0x9C, 0x50, 0x30, 255)
CLARO = (0xFB, 0xF8, 0xF3, 255)
VAZIO = (0, 0, 0, 0)


def dentro_arredondado(x, y, x0, y0, x1, y1, raio):
    if x < x0 or x >= x1 or y < y0 or y >= y1:
        return False
    cx = min(max(x, x0 + raio), x1 - raio - 1)
    cy = min(max(y, y0 + raio), y1 - raio - 1)
    return (x - cx) ** 2 + (y - cy) ** 2 <= raio * raio


def pixel(x, y):
    if not dentro_arredondado(x, y, 0, 0, L, L, 224):
        return VAZIO
    if dentro_arredondado(x, y, 272, 448, 752, 800, 64):
        return CLARO
    dx, dy = x - 512, y - 352
    d2 = dx * dx + dy * dy
    if y <= 352 and 124 * 124 <= d2 <= 196 * 196:
        return CLARO
    if 352 < y < 460 and (316 <= x <= 388 or 636 <= x <= 708):
        return CLARO
    return FUNDO


def bloco(tipo, dados):
    crc = zlib.crc32(tipo + dados) & 0xFFFFFFFF
    return struct.pack(">I", len(dados)) + tipo + dados + struct.pack(">I", crc)


def main():
    linhas = bytearray()
    for y in range(L):
        linhas.append(0)
        for x in range(L):
            linhas.extend(pixel(x, y))
    png = (
        b"\x89PNG\r\n\x1a\n"
        + bloco(b"IHDR", struct.pack(">IIBBBBB", L, L, 8, 6, 0, 0, 0))
        + bloco(b"IDAT", zlib.compress(bytes(linhas), 9))
        + bloco(b"IEND", b"")
    )
    with open(sys.argv[1], "wb") as arquivo:
        arquivo.write(png)


if __name__ == "__main__":
    main()
