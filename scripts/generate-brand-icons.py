"""Export native icons from the approved, byte-preserved Runnel PNG master.
Requires Pillow in the developer environment; never reads captured user data.
"""
from pathlib import Path
from PIL import Image
import shutil

root=Path(__file__).resolve().parent.parent
brand=root/'apps/desktop/src/assets/brand'
icons=root/'apps/desktop/src-tauri/icons'
image=Image.open(brand/'runnel.png').convert('RGBA')
assert image.size==(1024,1024)
icons.mkdir(parents=True,exist_ok=True)
for size in [16,20,24,32,40,48,64,128,256,512,1024]:
    output=icons/f'{size}x{size}.png'
    if size==1024: shutil.copy2(brand/'runnel.png',output)
    elif size==512: shutil.copy2(brand/'runnel-512.png',output)
    else: image.resize((size,size),Image.Resampling.LANCZOS).save(output)
shutil.copy2(brand/'runnel.png',icons/'icon.png')
image.save(icons/'icon.ico',sizes=[(s,s) for s in [16,20,24,32,40,48,64,128,256]])
image.save(icons/'icon.icns',format='ICNS')
shutil.copy2(icons/'64x64.png',icons/'tray.png')
shutil.copy2(icons/'256x256.png',icons/'128x128@2x.png')
companion=root/'extensions/browser/icons';companion.mkdir(parents=True,exist_ok=True)
for size in [16,32,48,128]: shutil.copy2(icons/f'{size}x{size}.png',companion/f'{size}.png')
print('Runnel native icons exported; supplied SVG and PNG masters unchanged.')