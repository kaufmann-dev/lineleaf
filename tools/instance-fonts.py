# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools"]
# ///
"""Writes the static Inter SemiBold that egui needs for bold text: `uv run tools/instance-fonts.py`.

egui draws only the default instance of a variable font, so the weight for headings and strong
text is instanced from the bundled variable Inter."""

from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

fonts = Path(__file__).resolve().parent.parent / "assets" / "fonts"
font = instantiateVariableFont(TTFont(fonts / "Inter.ttf"), {"wght": 600, "opsz": 14}, updateFontNames=True)
font.save(fonts / "Inter-SemiBold.ttf")
print("wrote", fonts / "Inter-SemiBold.ttf")
