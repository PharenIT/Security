"""Build native icons using the Pharen press kit mark."""
from pathlib import Path
from PIL import Image, ImageDraw

root = Path(__file__).resolve().parents[1]
source = Image.open(root / "packaging/pharen-mark.png").convert("RGBA")
mark = source.crop(source.getbbox())
mark.thumbnail((680, 680), Image.Resampling.LANCZOS)
icon = Image.new("RGBA", (1024, 1024))
ImageDraw.Draw(icon).rounded_rectangle((40, 40, 984, 984), radius=214, fill="#f7f7f4")
icon.alpha_composite(mark, ((1024-mark.width)//2, (1024-mark.height)//2))
destination = root / "desktop/icons"
icon.resize((256, 256), Image.Resampling.LANCZOS).save(destination / "icon.png")
icon.save(destination / "icon.ico")
icon.save(destination / "icon.icns")
