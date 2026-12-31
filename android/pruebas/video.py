"""Video para la cámara simulada: mesa vacía, una hoja, mesa, otra hoja."""
import subprocess
from PIL import Image
F = 'pruebas/fotos/'
def cuadro(n, a):
    # La cámara del teléfono está girada un cuarto de vuelta respecto de la pantalla.
    im = Image.open(F + n + '.jpg').convert('RGB'); w, h = im.size
    im.rotate(90, expand=True).resize((1280, 960)).save(f'/tmp/c{a}.png')
for i, n in enumerate(['mesa-madera', 'madera', 'mesa-madera', 'noche']): cuadro(n, i)
open('/tmp/c.txt', 'w').write(''.join(f"file '/tmp/c{i}.png'\nduration {d}\n" for i, d in enumerate([4, 14, 3, 14])) + "file '/tmp/c3.png'\n")
subprocess.run('ffmpeg -y -loglevel error -f concat -safe 0 -i /tmp/c.txt -vf fps=15,format=yuv420p -c:v libx264 -crf 12 /tmp/hojas.mp4', shell=True, check=True)
