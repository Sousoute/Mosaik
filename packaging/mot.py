"""Redessine assets/mot.png, silhouette du mot de l'écran de lancement (Pillow requis)."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

CELL, EDGE, GAP = 40, 7, 15  # carreau (voir splash.rs), épaississement et écart des lettres
assets = Path(__file__).parent.parent / "assets"
font = ImageFont.truetype(str(assets / "Atkinson-700.ttf"), 420)
word = "Mosaïk"
_, top, _, bottom = font.getbbox(word, stroke_width=EDGE)
wide = int(font.getlength(word)) + GAP * (len(word) - 1) + 2 * EDGE
size = [-(-n // CELL) * CELL for n in (wide, bottom - top)]
img = Image.new("L", size)
x, y = (size[0] - wide) // 2 + EDGE, (size[1] - (bottom - top)) // 2 - top
for c in word:
    ImageDraw.Draw(img).text((x, y), c, font=font, fill=255, stroke_width=EDGE)
    x += font.getlength(c) + GAP
img.save(assets / "mot.png", optimize=True)
