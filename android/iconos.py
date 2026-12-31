# Genera los iconos de Android a partir del mismo dibujo de recursos/icono/gen.py.
import sys, subprocess, re, os
sys.path.insert(0, 'recursos/icono')
import gen
R = 'android/app/src/main/res'
os.makedirs(R + '/drawable-xxxhdpi', exist_ok=True)
def pintar(svg, lado, salida):
    open('/tmp/i.svg', 'w').write(svg)
    subprocess.run(['rsvg-convert', '-w', str(lado), '-h', str(lado), '/tmp/i.svg', '-o', '/tmp/i.png'], check=True)
    from PIL import Image
    Image.open('/tmp/i.png').save(f'{R}/drawable-xxxhdpi/{salida}.webp', lossless=True, quality=100)
def centrado(svg, escala, total=512):
    cuerpo = re.search(r'<svg[^>]*>(.*)</svg>', svg, re.S).group(1)
    d = total * (1 - escala) / 2
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total} {total}"><g transform="translate({d},{d}) scale({escala})">{cuerpo}</g></svg>'
pintar(centrado(gen.svg(), .60), 432, 'icono_frente')
pintar(centrado(gen.svg(), .64), 960, 'inicio')
mono = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><defs><mask id="m"><rect width="512" height="512" fill="white"/><text x="256" y="350" font-family="Poppins" font-weight="700" font-size="140" text-anchor="middle" fill="black">PDF</text></mask></defs><g mask="url(#m)" fill="white"><path d="{gen.SHEET}"/><path d="{gen.LEAF}"/></g></svg>'
pintar(centrado(mono, .56), 432, 'icono_mono')
glifo = re.search(r'const val SCAN = "\\u(\w+)"', open('android/app/src/main/java/com/bernardofunes/lexleo/Ic.kt').read()).group(1)
os.makedirs('/root/.fonts', exist_ok=True)
subprocess.run('cp android/app/src/main/assets/iconos.ttf /root/.fonts/ && fc-cache -f', shell=True, check=True)
pintar(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><text x="256" y="356" font-family="Phosphor Light, Phosphor-Light" font-size="230" text-anchor="middle" fill="#EFEFEF">&#x{glifo};</text></svg>', 432, 'atajo_frente')
